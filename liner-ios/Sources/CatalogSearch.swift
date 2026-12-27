import Foundation

enum CatalogSource: String, CaseIterable {
    case combined = "Все", youtube = "YouTube", spotify = "Spotify", soundCloud = "SoundCloud", bandcamp = "Bandcamp"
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
    private static func props(_ data: Data) throws -> [String: Any] {
        typealias Object = [String: Any]
        guard data.count <= 4_000_000, let html = String(data: data, encoding: .utf8),
              let marker = html.range(of: #"<script[^>]*\bid=["']__NEXT_DATA__["'][^>]*>"#, options: .regularExpression),
              let end = html[marker.upperBound...].range(of: "</script>"),
              let root = try JSONSerialization.jsonObject(with: Data(html[marker.upperBound..<end.lowerBound].utf8)) as? Object,
              let props = root["props"] as? Object, let page = props["pageProps"] as? Object
        else { throw URLError(.cannotParseResponse) }
        return page
    }

    private static func store(_ page: [String: Any]) throws -> [String: Any] {
        guard let state = page["initialStoreState"] as? [String: Any],
              let entities = state["entities"] as? [String: Any] else { throw URLError(.cannotParseResponse) }
        return entities
    }

    static func entities(_ data: Data) throws -> [String: Any] { try store(props(data)) }

    static func parse(_ data: Data, permalink: Bool) throws -> [Track] {
        typealias Object = [String: Any]
        let page = try props(data)
        let entities = try store(page)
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
        let songs = keys.compactMap { track($0, entities: entities) }
        if permalink && songs.isEmpty { throw URLError(.resourceUnavailable) }
        return songs
    }

    static func track(_ key: String, entities: [String: Any]) -> Track? {
        typealias Object = [String: Any]
        guard let tracks = entities["tracks"] as? [String: Object],
              let users = entities["users"] as? [String: Object] else { return nil }
        guard let t = tracks[key]?["data"] as? Object, let id = t["id"] as? Int, id > 0,
              key == "soundcloud:tracks:\(id)", let title = t["title"] as? String, !title.isEmpty,
              let userID = t["user"] as? String, let user = users[userID]?["data"] as? Object,
              let uploader = user["username"] as? String, t["streamable"] as? Bool != false,
              t["public"] as? Bool != false, (t["sharing"] as? String ?? "public") == "public",
              !["SNIP", "BLOCK"].contains(t["policy"] as? String ?? "") else { return nil }
        if let full = t["full_duration"] as? Double, let actual = t["duration"] as? Double,
           full > actual + 5000 { return nil }
        let published = (t["publisher_metadata"] as? Object)?["artist"] as? String
        let numericID = (user["id"] as? Int) ?? (userID.hasPrefix("soundcloud:users:") ? Int(userID.dropFirst("soundcloud:users:".count)) : nil)
        let profile = numericID.flatMap { $0 > 0 ? "sc:user:\($0)" : nil }
        // Only the uploader ID identifies a SoundCloud profile. Publisher credit may refer to another artist.
        let artist = profile == nil ? ((published?.isEmpty == false ? published : nil) ?? uploader) : uploader
        var cover: Track.Cover?
        if let raw = t["artwork_url"] as? String, let url = URL(string: raw),
           url.scheme == "https", url.host?.hasSuffix(".sndcdn.com") == true {
            cover = .init(url: raw.replacingOccurrences(of: "-large.", with: "-t500x500."),
                          fallbackUrl: raw, width: nil, height: nil)
        }
        let formats = (t["media"] as? Object)?["transcodings"] as? [Object] ?? []
        let full = formats.filter { $0["snipped"] as? Bool != true }
        let encryptedOnly = !full.isEmpty && full.allSatisfy {
            guard let proto = ($0["format"] as? Object)?["protocol"] as? String else { return false }
            return ["cbc-encrypted-hls", "ctr-encrypted-hls"].contains(proto)
        }
        return Track(id: "sc:\(id)", title: title, artists: [.init(id: profile, name: artist)],
                     durationMs: t["duration"] as? Double, album: nil, cover: cover,
                     explicit: nil, audioVariant: nil, type: "track", playCount: t["playback_count"] as? Double,
                     encryptedOnlyOnSoundCloud: encryptedOnly)
    }

    static func profile(id: String, name: String, songs: [Track]) -> CollectionItem {
        var seen = Set<String>()
        let owned = songs.filter { song in
            song.id.hasPrefix("sc:") && song.artists.contains { $0.id == id } && seen.insert(song.id).inserted
        }
        return CollectionItem(id: id, title: nil, name: name, cover: owned.first?.cover, coverUrls: nil,
                              trackCount: owned.count, description: nil, isPublic: nil, bio: nil,
                              tracks: owned, albums: nil, singles: nil)
    }

    static func artists(in songs: [Track], matching query: String) -> [SearchHit] {
        var seen = Set<String>()
        return songs.flatMap(\.artists).compactMap { artist in
            guard let id = artist.id, id.hasPrefix("sc:user:"),
                  artist.name.localizedStandardContains(query), seen.insert(id).inserted else { return nil }
            return SearchHit(profile: profile(id: id, name: artist.name, songs: songs))
        }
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

enum SearchSpelling {
    private static let table = Dictionary(uniqueKeysWithValues: zip("абвгдеёжзийклмнопрстуфхцчшщъыьэюя", ["a","b","v","g","d","e","yo","zh","z","i","y","k","l","m","n","o","p","r","s","t","u","f","kh","ts","ch","sh","shch","","y","","e","yu","ya"]))
    private static let reverse: [(String, String)] = [
        ("shch","щ"), ("sch","щ"), ("zh","ж"), ("kh","х"), ("ts","ц"), ("ch","ч"),
        ("sh","ш"), ("yo","ё"), ("yu","ю"), ("ya","я"), ("iy","ий"), ("yy","ый"),
        ("e","е"), ("y","ы"), ("h","х"), ("j","й"), ("c","к"), ("w","в")
    ] + table.compactMap { $0.value.count == 1 ? ($0.value, String($0.key)) : nil }

    static func key(_ text: String) -> String {
        text.lowercased().split { !$0.isLetter && !$0.isNumber }.joined(separator: " ")
    }

    static func latin(_ text: String) -> String {
        text.lowercased().map { table[$0] ?? String($0) }.joined()
    }

    static func alternative(_ input: String) -> String? {
        let q = input.lowercased()
        guard !q.contains("/"), !q.contains(":"), q.filter(\.isLetter).count >= 3 else { return nil }
        if q.contains(where: { table[$0] != nil }) { return latin(q) }
        guard q.allSatisfy(\.isASCII) else { return nil }
        var rest = q[...], result = ""
        while let c = rest.first {
            if let (prefix, letter) = reverse.first(where: { rest.hasPrefix($0.0) }) {
                result += letter
                rest = rest.dropFirst(prefix.count)
            } else {
                result.append(c)
                rest = rest.dropFirst()
            }
        }
        return result == q ? nil : result
    }

    static func matcher(_ query: String) -> (String) -> Bool {
        let words = key(latin(query)).split(separator: " ")
        return { label in
            let value = key(latin(label))
            return words.allSatisfy { value.contains($0) }
        }
    }
}

// A public page is metadata, not a playable Track. Never put it in a queue or download.
struct BandcampPage: Identifiable, Equatable, Sendable {
    let url: URL
    let title: String
    let artist: String
    let image: URL?
    var id: URL { url }

    private static func pageURL(_ raw: String) -> URL? {
        guard var parts = URLComponents(string: raw), parts.scheme == "https",
              parts.user == nil, parts.password == nil, parts.port == nil,
              let host = parts.host, host.range(of: #"^[a-z0-9-]+\.bandcamp\.com$"#, options: .regularExpression) != nil,
              parts.percentEncodedPath.range(of: #"^/track/[a-zA-Z0-9_-]+/?$"#, options: .regularExpression) != nil
        else { return nil }
        parts.query = nil
        parts.fragment = nil
        return parts.url
    }

    static func parse(_ data: Data, query: String) throws -> [Self] {
        typealias Object = [String: Any]
        guard data.count < 2_000_000, let root = try JSONSerialization.jsonObject(with: data) as? Object,
              let auto = root["auto"] as? Object, let rows = auto["results"] as? [Object]
        else { throw URLError(.cannotParseResponse) }
        let key = SearchSpelling.key(query)
        var seen = Set<URL>()
        var exact = [Self](), other = [Self]()
        for row in rows.prefix(60) {
            guard row["type"] as? String == "t",
                  let title = (row["name"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
                  let artist = (row["band_name"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
                  !title.isEmpty, !artist.isEmpty, let raw = row["item_url_path"] as? String,
                  let url = pageURL(raw), seen.insert(url).inserted else { continue }
            let image = (row["img"] as? String).flatMap { raw -> URL? in
                guard raw.range(of: #"^https://f[0-9]+\.bcbits\.com/img/[0-9_]+\.jpg$"#, options: .regularExpression) != nil else { return nil }
                return URL(string: raw)
            }
            let page = Self(url: url, title: title, artist: artist, image: image)
            let name = SearchSpelling.key(title), credit = SearchSpelling.key(artist)
            if [name, credit, name + " " + credit, credit + " " + name].contains(key) {
                exact.append(page)
            } else {
                other.append(page)
            }
        }
        return exact + other
    }

    // Only suggest a unique artist/title match. Preserve version words such as "remix".
    static func match(_ song: Track, in pages: [Self]) -> Self? {
        let title = SearchSpelling.key(song.title), artist = SearchSpelling.key(song.artist)
        guard !title.isEmpty, !artist.isEmpty else { return nil }
        let matches = pages.filter { SearchSpelling.key($0.title) == title && SearchSpelling.key($0.artist) == artist }
        return matches.count == 1 ? matches.first : nil
    }
}

extension Worker {
    func bandcampPages(_ query: String) async throws -> [BandcampPage] {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard (2...256).contains(q.count), !q.contains("://"), !SearchSpelling.key(q).isEmpty else { return [] }
        var request = URLRequest(url: URL(string: "https://bandcamp.com/api/bcsearch_public_api/1/autocomplete_elastic")!,
                                 timeoutInterval: 4)
        request.httpShouldHandleCookies = false
        request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONSerialization.data(withJSONObject: [
            "search_text": q, "search_filter": "t", "full_page": false
        ])
        let (data, reply) = try await http.data(for: request)
        try Task.checkCancellation()
        guard (reply as? HTTPURLResponse)?.statusCode == 200 else { throw URLError(.badServerResponse) }
        return try BandcampPage.parse(data, query: q)
    }
}

struct CatalogResults {
    var pages: [BandcampPage] = []
    var releases: [Track] = []
    var songs: [Track] = []
    var hits: [SearchHit] = []
    var unavailable: [String] = []

    static func merge(_ lists: [[Track]], query: String) -> [Track] {
        var positions = [String: Int]()
        var songs: [Track] = []
        for i in 0..<(lists.map(\.count).max() ?? 0) {
            for list in lists where i < list.count {
                let song = list[i]
                if let index = positions[song.id] {
                    if songs[index].matchedSoundCloud == nil { songs[index].matchedSoundCloud = song.matchedSoundCloud }
                    let old = songs[index].artists
                    if song.artists.count > old.count ||
                        (song.artists.count == old.count && song.artists.compactMap(\.id).count > old.compactMap(\.id).count) {
                        songs[index].artists = song.artists
                    }
                } else {
                    positions[song.id] = songs.count
                    songs.append(song)
                }
            }
        }
        var records = [String: [(String, Int)]]()
        let matches = SearchSpelling.matcher(query)
        var unique = [Track]()
        for song in songs {
            if let key = song.recordingKey {
                let platform: String
                switch song.id.split(separator: ":").first {
                case "bc": platform = "bc"
                case "bc0": platform = "bc0"
                case "sc": platform = "sc"
                case "sp", "spotify": platform = "sp"
                default: platform = "yt"
                }
                if let (_, i) = records[key]?.first(where: { source, index in
                    source != platform && song.sameRecording(as: unique[index])
                }) {
                    if platform == "sc", unique[i].matchedSoundCloud == nil {
                        unique[i].matchedSoundCloud = song.id
                        unique[i].encryptedOnlyOnSoundCloud = song.encryptedOnlyOnSoundCloud
                    }
                    continue
                }
                records[key, default: []].append((platform, unique.count))
            }
            unique.append(song)
        }
        let q = SearchSpelling.key(query)
        var exact = [Track](), top = [Track](), rest = [Track]()
        for song in unique {
            let name = SearchSpelling.key(song.title)
            let artist = SearchSpelling.key(song.artist)
            if !artist.isEmpty && [name + " " + artist, artist + " " + name].contains(q) { exact.append(song) }
            else if matches(song.title + " " + song.artist) { top.append(song) }
            else { rest.append(song) }
        }
        return exact + top + rest
    }
}

extension Worker {
    func results(_ query: String, kind: Kind, source: CatalogSource,
                 collection: Bandcamp? = nil,
                 onUpdate: (@MainActor (CatalogResults) -> Void)? = nil) async throws -> CatalogResults {
        let base = try await searchOnce(query, kind: kind, source: source, collection: collection, onUpdate: onUpdate)
        try Task.checkCancellation()
        guard source == .combined, let other = SearchSpelling.alternative(query) else { return base }
        let matches = SearchSpelling.matcher(query)
        guard !base.songs.contains(where: { matches($0.title + " " + $0.artist) }),
              !base.hits.contains(where: { matches($0.item?.label ?? "") }) else { return base }
        await onUpdate?(base)
        try Task.checkCancellation()
        let extra = try await searchOnce(other, kind: kind, source: source, collection: collection, onUpdate: nil)
        var seen = Set<String>()
        let hits = (base.hits + extra.hits).filter {
            guard let item = $0.item else { return false }
            return seen.insert(($0.kind?.rawValue ?? "") + "/" + item.id).inserted
        }
        var seenPages = Set<URL>()
        let pages = (base.pages + extra.pages).filter { seenPages.insert($0.url).inserted }
        return CatalogResults(pages: pages, songs: CatalogResults.merge([base.songs, extra.songs], query: query),
                              hits: hits, unavailable: base.unavailable)
    }

    private func searchOnce(_ query: String, kind: Kind, source: CatalogSource,
                            collection: Bandcamp?, onUpdate: (@MainActor (CatalogResults) -> Void)?) async throws -> CatalogResults {
        if let albumID = SoundCloud.albumID(query) {
            let item = try await SoundCloud.album(albumID, http: http)
            return CatalogResults(hits: [SearchHit(album: item)])
        }
        if SoundCloud.path(query) != nil {
            return CatalogResults(songs: try await SoundCloud.fetch(query, http: http))
        }
        var sources: [CatalogSource] = source == .combined ? [.youtube, .spotify, .soundCloud] : [source]
        if publicBandcampEnabled && source == .combined && (kind == .track || kind == .all) { sources.append(.bandcamp) }
        if kind == .album || kind == .playlist { sources.removeAll { $0 == .soundCloud } }
        return try await withThrowingTaskGroup(of: (Int, CatalogResults).self) { group in
            // Track search can finish independently of the server's mixed catalogue.
            let direct = sources.contains(.youtube) && (kind == .all || kind == .track)
            if direct {
                let slot = sources.count
                group.addTask {
                    let tracks = (try? await deviceSearch(query)) ?? []
                    try Task.checkCancellation()
                    return (slot, CatalogResults(songs: tracks))
                }
            }
            let bandcampSlot = sources.count + (direct ? 1 : 0)
            let includeCollection = source == .combined && (kind == .all || kind == .track) && collection != nil
            let pageSlot = bandcampSlot + (includeCollection ? 1 : 0)
            let includePages = sources.contains(.bandcamp) && (kind == .track || kind == .all)
            let albumSlot = pageSlot + (includePages ? 1 : 0)
            let includeAlbums = (source == .combined || source == .soundCloud) && (kind == .album || kind == .all)
            if includeAlbums {
                group.addTask {
                    do {
                        let albums = try await SoundCloud.albums(query, http: http)
                        return (albumSlot, CatalogResults(hits: albums.map { SearchHit(album: $0) }))
                    } catch {
                        try Task.checkCancellation()
                        return (albumSlot, CatalogResults(unavailable: kind == .album ? ["SoundCloud"] : []))
                    }
                }
            }
            if includePages {
                group.addTask {
                    do {
                        return (pageSlot, CatalogResults(pages: try await bandcampPages(query)))
                    } catch {
                        try Task.checkCancellation()
                        return (pageSlot, CatalogResults(unavailable: ["Bandcamp"]))
                    }
                }
            }
            if includeCollection, let collection {
                group.addTask {
                    do {
                        let tracks = try await collection.search(query, http: http)
                        return (bandcampSlot, CatalogResults(songs: tracks))
                    } catch {
                        try Task.checkCancellation()
                        return (bandcampSlot, CatalogResults(unavailable: ["Коллекция Bandcamp"]))
                    }
                }
            }
            for (index, provider) in sources.enumerated() {
                group.addTask {
                    do {
                        if provider == .bandcamp {
                            let tracks = try await bandcampTracks(query)
                            return (index, CatalogResults(songs: tracks))
                        }
                        if provider == .soundCloud {
                            let tracks = try await SoundCloud.fetch(query, http: http)
                            let hits = kind == .track ? [] : SoundCloud.artists(in: tracks, matching: query)
                            return (index, CatalogResults(songs: kind == .artist ? [] : tracks, hits: hits))
                        }
                        let hits: [SearchHit] = try await catalog(query, kind: kind, spotify: provider == .spotify)
                        return (index, CatalogResults(songs: hits.compactMap(\.song), hits: hits.filter { $0.item != nil }))
                    } catch {
                        try Task.checkCancellation()
                        return (index, CatalogResults(unavailable: [provider.rawValue]))
                    }
                }
            }
            var ordered = Array(repeating: CatalogResults(), count: albumSlot + (includeAlbums ? 1 : 0))
            var requestedArtist = false
            func snapshot() -> CatalogResults {
                var seen = Set<String>()
                // Prefer a complete SoundCloud album over a duplicate card, keeping the
                // original title and artist together for deluxe/live versions.
                var seenAlbums = Set<String>()
                let allHits = ordered.flatMap(\.hits)
                let hits = (allHits.filter { $0.item?.id.hasPrefix("sc:album:") == true }
                          + allHits.filter { $0.item?.id.hasPrefix("sc:album:") != true }).filter {
                    guard let item = $0.item else { return false }
                    if $0.kind == .album, let artist = item.artists?.first?.name, !artist.isEmpty, !item.label.isEmpty {
                        let key = SearchSpelling.key(item.label) + "|" + SearchSpelling.key(artist)
                        guard seenAlbums.insert(key).inserted else { return false }
                    }
                    return seen.insert(($0.kind?.rawValue ?? "") + "/" + item.id).inserted
                }
                var failures = ordered.flatMap(\.unavailable)
                if direct && !ordered[sources.count].songs.isEmpty {
                    failures.removeAll { $0 == CatalogSource.youtube.rawValue }
                }
                let pages = ordered.flatMap(\.pages)
                if !pages.isEmpty { failures.removeAll { $0 == "Bandcamp" } }
                var failed = Set<String>()
                failures = failures.filter { failed.insert($0).inserted }
                let releases = ordered.flatMap(\.releases)
                let songs = CatalogResults.merge(ordered.map(\.songs), query: query)
                var ranked = [Track](), used = Set<String>()
                for release in releases {
                    if let song = songs.first(where: { Audiomack.confirmed(release, $0) }),
                       used.insert(song.id).inserted { ranked.append(song) }
                }
                // Bandcamp can corroborate an exact result, but never supplies a web-only row.
                let q = SearchSpelling.key(query)
                for page in pages.prefix(3) {
                    let name = SearchSpelling.key(page.title), artist = SearchSpelling.key(page.artist)
                    guard [name, artist + " " + name, name + " " + artist].contains(q) else { continue }
                    if let song = songs.first(where: { SearchSpelling.key($0.title) == name && SearchSpelling.key($0.artist) == artist }),
                       used.insert(song.id).inserted { ranked.append(song) }
                }
                return CatalogResults(pages: pages, releases: releases, songs: ranked + songs.filter { !used.contains($0.id) },
                                      hits: hits, unavailable: failures)
            }
            var completed = 0
            for try await (index, result) in group {
                try Task.checkCancellation()
                ordered[index] = result
                completed += 1
                if !requestedArtist, source == .combined, kind == .track || kind == .all,
                   let artist = Audiomack.artist(for: query, songs: result.songs, hits: result.hits) {
                    requestedArtist = true
                    let slot = ordered.count
                    let known = ordered.flatMap(\.songs)
                    ordered.append(CatalogResults())
                    group.addTask {
                        let data = try? await Audiomack.discover(artist: artist, query: query, known: known, http: http)
                        try Task.checkCancellation()
                        return (slot, data ?? CatalogResults())
                    }
                }
                if completed < ordered.count, !result.songs.isEmpty || !result.hits.isEmpty || !result.pages.isEmpty || !result.releases.isEmpty {
                    await onUpdate?(snapshot())
                }
            }
            return snapshot()
        }
    }
}

// An explicit development launch can compare the current network and the public
// catalogues. Never run on a normal launch, request audio or persist an IP address.
extension Worker {
    func diagnoseCatalogIfRequested() async {
        let env = ProcessInfo.processInfo.environment
        guard env["VASYAN_CATALOG_CHECK"] == "1" else { return }
        let file = URL.cachesDirectory.appendingPathComponent("catalog-check.txt")
        var lines = [Date().ISO8601Format()]
        func record(_ line: String) {
            lines.append(line)
            try? lines.joined(separator: "\n").write(to: file, atomically: true, encoding: .utf8)
        }
        do {
            var req = URLRequest(url: URL(string: "https://\(Self.host)/cdn-cgi/trace")!,
                                 cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 5)
            req.httpShouldHandleCookies = false
            let (body, _) = try await http.data(for: req)
            let fields = String(decoding: body.prefix(4096), as: UTF8.self).components(separatedBy: .newlines)
                .filter { $0.range(of: #"^(loc=[A-Z]{2}|colo=[A-Z]{3})$"#, options: .regularExpression) != nil }
            record("Cloudflare " + fields.joined(separator: " "))
        } catch { record("Cloudflare error \((error as NSError).code)") }
        if let artist = env["VASYAN_CHECK_ARTIST"], let title = env["VASYAN_CHECK_TITLE"] {
            let query = artist + " " + title
            let songs = try? await SoundCloud.fetch(query, http: http)
            let matches = songs?.filter {
                SearchSpelling.key($0.title) == SearchSpelling.key(title) &&
                SearchSpelling.key($0.artist) == SearchSpelling.key(artist)
            }
            record("SoundCloud matches \(matches?.count ?? -1)")
            do {
                let releases = try await Audiomack.releases(artist: artist, http: http)
                let count = releases.filter { SearchSpelling.key($0.title) == SearchSpelling.key(title) }.count
                record("Audiomack matches \(count)")
                if let song = matches?.first {
                    record("Agree on recording \(releases.contains { Audiomack.confirmed($0, song) })")
                }
            } catch {
                record("Audiomack error \((error as? ServiceError)?.status ?? (error as NSError).code)")
            }
        }
        if let query = env["VASYAN_CHECK_ALBUM"] {
            do {
                let hits = try await SoundCloud.albums(query, http: http)
                guard let first = hits.first else { record("No album"); return }
                let album = try await SoundCloud.album(first.id, http: http)
                record("SoundCloud \(first.id): \(album.tracks?.count ?? 0)/\(album.trackCount ?? 0)")
                record("SoundCloud encrypted-only \(album.tracks?.filter(\.encryptedOnlyOnSoundCloud).count ?? 0)")
            } catch { record("SoundCloud album error \((error as NSError).code)") }
        }
        record("Done")
    }
}
