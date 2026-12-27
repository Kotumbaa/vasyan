import Foundation

// Public catalogue metadata only. An am: ID never identifies a playback URL.
enum Audiomack {
    private typealias Object = [String: Any]
    private static let maxBytes = 2_000_000

    private static func slug(_ name: String) -> String? {
        let value = name.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
            .split(separator: " ").joined(separator: "-")
        guard value.range(of: #"^[a-z0-9][a-z0-9_-]{0,79}$"#, options: .regularExpression) != nil
        else { return nil }
        return value
    }

    static func releases(artist: String, http: URLSession) async throws -> [Track] {
        guard let handle = slug(artist), let url = URL(string: "https://audiomack.com/\(handle)/songs")
        else { return [] }
        var target = url
        for attempt in 0...1 {
            var request = URLRequest(url: target, timeoutInterval: 4)
            request.httpShouldHandleCookies = false
            request.setValue("text/html", forHTTPHeaderField: "Accept")
            let (data, reply) = try await http.data(for: request)
            try Task.checkCancellation()
            guard let response = reply as? HTTPURLResponse, response.url == target else {
                throw URLError(.badServerResponse)
            }
            if response.statusCode == 200 { return try parse(data, artist: artist) }
            // Worker.live blocks redirects. Only follow the provider's language
            // prefix on the very same public artist path, at most once.
            guard attempt == 0, [301,302,307,308].contains(response.statusCode),
                  let location = response.value(forHTTPHeaderField: "Location"),
                  let next = localizedURL(location, original: url) else {
                throw ServiceError(message: "Каталог Audiomack недоступен.", status: response.statusCode)
            }
            target = next
        }
        throw URLError(.badServerResponse)
    }

    static func localizedURL(_ location: String, original: URL) -> URL? {
        guard let parts = URLComponents(string: location),
              parts.scheme == nil || parts.scheme == "https",
              parts.host == nil || parts.host == "audiomack.com",
              parts.user == nil, parts.password == nil, parts.port == nil,
              parts.query == nil, parts.fragment == nil,
              parts.percentEncodedPath.hasSuffix(original.path) else { return nil }
        let prefix = String(parts.percentEncodedPath.dropLast(original.path.count))
        guard prefix.range(of: #"^/[a-z]{2}(-[a-zA-Z]{2})?$"#, options: .regularExpression) != nil else { return nil }
        return URL(string: "https://audiomack.com" + prefix + original.path)
    }

    static func parse(_ data: Data, artist: String) throws -> [Track] {
        guard let handle = slug(artist) else { return [] }
        guard data.count <= maxBytes, let html = String(data: data, encoding: .utf8)
        else { throw URLError(.cannotParseResponse) }

        // Flight records can span several JSON string chunks. Do not execute scripts.
        var records = ""
        for script in html.components(separatedBy: "self.__next_f.push(").dropFirst() {
            guard let end = script.range(of: ")</script>"),
                  let chunk = try? JSONSerialization.jsonObject(with: Data(script[..<end.lowerBound].utf8)) as? [Any],
                  chunk.count == 2, chunk[0] as? Int == 1, let text = chunk[1] as? String else { continue }
            records += text
        }
        var seen = Set<String>()
        var tracks = [Track]()
        var found = false
        for record in records.split(separator: "\n") {
            guard record.contains(#""highlights""#) || record.contains(#""topSongs""#),
                  let colon = record.firstIndex(of: ":"),
                  let fields = try? JSONSerialization.jsonObject(with: Data(record[record.index(after: colon)...].utf8)) as? [Any],
                  fields.count == 4, let profile = fields[3] as? Object else { continue }
            for section in ["highlights", "topSongs"] {
                guard let entries = profile[section] as? [Any] else { continue }
                found = true
                for case let row as Object in entries {
                    if let song = track(row, handle: handle), seen.insert(song.id).inserted {
                        tracks.append(song)
                    }
                }
            }
        }
        guard found else { throw URLError(.cannotParseResponse) }
        return tracks
    }

    private static func track(_ row: Object, handle: String) -> Track? {
        guard let kind = row["type"] as? String, kind == "song" || kind == "track",
              row["status"] as? String == "complete",
              row["isPrivate"] as? Bool == false, row["isPremiumOnly"] as? Bool == false,
              row["isGeoLocked"] as? Bool == false, row["isBlockedInUserCountry"] as? Bool == false,
              !["isPreview", "isPreviewOnly", "isLocked", "isBlocked", "isUnreleased"].contains(where: { row[$0] as? Bool == true }),
              row["repostedBy"] == nil || row["repostedBy"] is NSNull,
              (row["secondsUntilRelease"] as? Double ?? .infinity) <= 0,
              (row["audiomackReleaseDate"] as? Double ?? 0) <= Date().timeIntervalSince1970,
              let owner = row["uploadedBy"] as? Object,
              owner["verificationStatus"] as? String == "yes", owner["accountType"] as? String == "artist",
              owner["slug"] as? String == handle, row["artistHref"] as? String == "/" + handle,
              let name = owner["name"] as? String, slug(name) == handle,
              let credits = row["artistName"] as? String,
              credits == name || credits.hasPrefix(name + " & "),
              let value = row["id"] as? String, let number = Int(value), number > 0, String(number) == value,
              let title = (row["title"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
              !title.isEmpty, title.count <= 512,
              let seconds = row["duration"] as? Double, seconds > 0, seconds.isFinite else { return nil }
        var cover: Track.Cover?
        if let raw = row["image"] as? String,
           raw.range(of: #"^https://i\.audiomack\.com/[a-zA-Z0-9_-]+/[a-zA-Z0-9_-]+\.(webp|jpe?g|png)$"#,
                     options: .regularExpression) != nil {
            cover = .init(url: raw, fallbackUrl: nil, width: nil, height: nil)
        }
        let artists = credits.components(separatedBy: " & ").filter { !$0.isEmpty }.map { Track.Artist(id: nil, name: $0) }
        return Track(id: "am:\(number)", title: title, artists: artists, durationMs: seconds * 1000,
                     album: nil, cover: cover, explicit: row["isExplicit"] as? Bool, audioVariant: nil, type: "track")
    }
}

extension Audiomack {
    // Limit discovery to one artist already present in the search results.
    static func artist(for query: String, songs: [Track], hits: [SearchHit]) -> String? {
        let q = SearchSpelling.key(query)
        let names = hits.filter { $0.kind == .artist }.compactMap { $0.item?.name }
            + songs.compactMap { $0.artists.first?.name }
        let candidates = names.filter {
            let key = SearchSpelling.key($0)
            return key.count >= 3 && (q == key || q.hasPrefix(key + " ") || q.hasSuffix(" " + key))
        }
        return candidates.max { $0.count < $1.count }
    }

    // A public listing alone must not create a dead play button. Look up at
    // most one missing release and require a matching full-length catalogue item.
    static func discover(artist: String, query: String, known: [Track], http: URLSession) async throws -> CatalogResults {
        let matches = SearchSpelling.matcher(query)
        let releases = try await releases(artist: artist, http: http).filter { matches($0.artist + " " + $0.title) }
        var result = CatalogResults(releases: releases)
        guard let first = releases.first, !known.contains(where: { confirmed(first, $0) }) else { return result }
        try Task.checkCancellation()
        let hits = (try? await SoundCloud.fetch(artist + " " + first.title, http: http)) ?? []
        try Task.checkCancellation()
        if let match = hits.first(where: { confirmed(first, $0) }) {
            result.songs = [match]
        }
        return result
    }

    static func confirmed(_ release: Track, _ other: Track) -> Bool {
        guard release.durationDifference(other) <= 2000,
              SearchSpelling.key(release.title) == SearchSpelling.key(other.title),
              release.explicit == nil || other.explicit == nil || release.explicit == other.explicit else { return false }
        if release.recordingKey == other.recordingKey { return true }
        // SoundCloud only supplies the uploader for some collaborations.
        guard other.id.hasPrefix("sc:"), other.artists.count == 1, release.artists.count > 1,
              let lead = release.artists.first else { return false }
        return SearchSpelling.key(lead.name) == SearchSpelling.key(other.artist)
    }
}
