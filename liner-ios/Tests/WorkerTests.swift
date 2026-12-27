import Foundation

// Offline contract checks. No real accounts or server calls.
private final class Stub: URLProtocol {
    static var reply: (URLRequest) -> (Int, String) = { _ in fatalError("Unexpected request") }
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() {
        let (status, body) = Self.reply(request)
        let response = HTTPURLResponse(url: request.url!, statusCode: status,
                                       httpVersion: nil, headerFields: nil)!
        let deliver = { [self] in
            client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
            client?.urlProtocol(self, didLoad: Data(body.utf8))
            client?.urlProtocolDidFinishLoading(self)
        }
        if (request.url?.path.hasPrefix("/api/subsonic/") == true || request.url?.path == "/v1/catalog/bandcamp") && status == 200 {
            let item = DispatchWorkItem(block: deliver)
            delayed = item
            DispatchQueue.global().asyncAfter(deadline: .now() + 0.3, execute: item)
        } else { deliver() }
    }
    private var delayed: DispatchWorkItem?
    override func stopLoading() { delayed?.cancel(); delayed = nil }
}

@main struct WorkerTests {
    static func main() async throws {
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [Stub.self]
        let api = Worker(http: URLSession(configuration: config))
        let build = IPhoneBuild(version: "0.6.0", number: 7)
        precondition(IPhoneBuild(version: "0.10.0", number: 1).newer(than: build))
        precondition(IPhoneBuild(version: "0.6.0", number: 8).newer(than: build))
        precondition(!IPhoneBuild(version: "0.5.1", number: 99).newer(than: build))
        precondition(!build.newer(than: build))
        Stub.reply = { req in
            precondition(req.url?.host == "raw.githubusercontent.com" && req.url!.path.contains("/ios-native/"))
            precondition(req.value(forHTTPHeaderField: "Authorization") == nil)
            return (200, #"{objects = {B = {isa = XCBuildConfiguration; name = Release; buildSettings = {PRODUCT_BUNDLE_IDENTIFIER = dev.vasyan.ios.localplayer; MARKETING_VERSION = 0.6.0; CURRENT_PROJECT_VERSION = 7; }; }; }; }"#)
        }
        let remote = try await IPhoneBuild.latest(http: api.http)
        precondition(remote == build && (try? IPhoneBuild.parse(Data("{}".utf8))) == nil)
        print("PASS: iPhone-specific update check, numeric versions and build numbers")
        let json = #"{"id":"yt:a/b","title":"Трек","artists":[{"name":"Artist"}],"cover":{"url":"https://example.org/c.jpg"}}"#
        Stub.reply = { req in
            precondition(req.url!.host == Worker.host && req.url!.path == "/v1/catalog/search")
            precondition(req.url!.absoluteString.contains("%2B"))
            precondition(req.value(forHTTPHeaderField: "Authorization") == nil)
            return (200, "{\"items\":[\(json)]}")
        }
        let song = try await api.search("Музыка + & ?")[0]
        precondition(SearchSpelling.alternative("кино") == "kino")
        precondition(SearchSpelling.alternative("zemfira") == "земфира")
        precondition(SearchSpelling.matcher("kino")("Кино"))
        precondition(SearchSpelling.alternative("https://example.org") == nil)
        func recording(_ id: String, _ title: String, _ duration: Double) -> Track {
            Track(id: id, title: title, artists: [.init(id: nil, name: "Artist")], durationMs: duration,
                  album: nil, cover: nil, explicit: nil, audioVariant: nil, type: "track")
        }
        let mergedVersions = CatalogResults.merge([[recording("yt:1", "Song!", 100000)],
            [recording("sp:1", "song", 101000), recording("sc:2", "Song (Live)", 101000),
             recording("sc:3", "Song", 130000)]], query: "song")
        precondition(mergedVersions.map(\.id) == ["yt:1", "sc:2", "sc:3"])
        let pinned = CatalogResults.merge([[recording("sp:42", "Song", 100000)],
                                           [recording("sc:123", "Song", 101000)]], query: "artist song")
        precondition(pinned.count == 1 && pinned[0].id == "sp:42" && pinned[0].matchedSoundCloud == "sc:123")
        let encodedTrack = try JSONEncoder().encode(pinned[0])
        precondition(!String(decoding: encodedTrack, as: UTF8.self).contains("sc:123"))
        Stub.reply = { req in
            let fields = URLComponents(url: req.url!, resolvingAgainstBaseURL: false)?.queryItems ?? []
            precondition(fields.contains(URLQueryItem(name: "videoId", value: "sc:123")))
            return (200, "{\"url\":\"https://\(Worker.host)/v1/stream/play\"}")
        }
        _ = try await api.resolve(pinned[0])
        print("PASS: transliteration, recording deduplication and retained SC match")
        let credits = Worker.artistCredits([
            ["text": "Artist, Jr.", "navigationEndpoint": ["browseEndpoint": ["browseId": "UC1"]]],
            ["text": ", "],
            ["text": "Guest", "navigationEndpoint": ["browseEndpoint": ["browseId": "UC2"]]],
            ["text": "Album", "navigationEndpoint": ["browseEndpoint": ["browseId": "MPRE123"]]],
            ["text": "Guest", "navigationEndpoint": ["browseEndpoint": ["browseId": "UC2"]]]
        ])
        precondition(credits.map(\.name) == ["Artist, Jr.", "Guest"] && credits.last?.id == "UC2")
        var duet = song
        duet.artists = credits
        let merged = CatalogResults.merge([[song], [duet]], query: "Guest")
        precondition(merged.count == 1 && merged.first?.artists == credits)
        print("PASS: distinct artist links, punctuation, albums and duplicate hits")
        precondition(song.artist == "Artist" && song.artwork != nil)

        Stub.reply = { req in
            precondition(req.url!.absoluteString.contains("type=all"))
            return (200, #"{"items":[{"id":"1","type":"track","title":"Song","artists":[]},{"id":"2","type":"artist","name":"A"},{"id":"3","type":"album"},{"id":"4","type":"playlist"},{"type":"unknown"}]}"#)
        }
        let hits: [SearchHit] = try await api.catalog("A", kind: .all, spotify: false)
        precondition(hits.compactMap(\.song).count == 1 && hits.compactMap(\.item).count == 3)
        precondition(Worker.host == "vasyan-worker.vasyan.workers.dev")
        let updated = Data(#"{"type":"vasyan-connect-beacon","deviceName":"PC","deviceId":"win","userId":"me","wsPort":45789}"#.utf8)
        precondition(PeerBeacon.parse(updated, ip: "10.0.0.4", uid: "me")?.id == "win")
        precondition(PeerBeacon.parse(updated, ip: "10.0.0.4", uid: "other") == nil)
        precondition(PeerBeacon.probes == ["VASYAN_DISCOVER", "LINER_DISCOVER"])
        let ms = try JSONEncoder().encode(PeerBeacon.milliseconds(123.456789))
        precondition(String(decoding: ms, as: UTF8.self) == "123457")
        precondition(PeerBeacon.milliseconds(.nan) == 0 && PeerBeacon.milliseconds(-1) == 0)
        let beacon = Data(#"{"type":"liner-connect-beacon","deviceName":"Mac","deviceId":"mac1","userId":"me","wsPort":45789}"#.utf8)
        precondition(PeerBeacon.parse(beacon, ip: "192.168.1.2", uid: "me")?.name == "Mac")
        precondition(PeerBeacon.parse(beacon, ip: "8.8.8.8", uid: "me") == nil)
        precondition(PeerBeacon.parse(beacon, ip: "192.168.1.2", uid: "other") == nil)
        for id in ["other", ""] {
            precondition(DesktopPeer.accept(ip: "10.0.0.1", name: "Mac", id: id, expected: "mac1",
                                            platform: "desktop", user: "me", account: "me") == nil)
        }
        precondition(DesktopPeer.accept(ip: "10.0.0.1", name: "Mac", id: "mac1", expected: "mac1",
                                        platform: "desktop", user: "me", account: "me")?.id == "mac1")
        var claim = PlaybackClaim()
        let now = Date()
        claim.set(true, now: now)
        claim.receive(playing: true, busy: false, now: now.addingTimeInterval(2))
        precondition(claim.phone)
        claim.receive(playing: true, busy: true, now: now.addingTimeInterval(3))
        precondition(claim.phone)
        claim.receive(playing: true, busy: false, now: now.addingTimeInterval(4))
        precondition(claim.remote(playing: false, slave: true, busy: false))
        precondition(!claim.remote(playing: true, slave: true, busy: true))

        Stub.reply = { _ in
            let alt = json.replacingOccurrences(of: "yt:a/b", with: "another")
            return (200, "{\"relatedTracks\":[\(json),\(alt),\(alt)]}")
        }
        let related = try await api.related(song, excluding: [])
        precondition(related.map(\.id) == ["another"])
        Stub.reply = { req in
            precondition(req.url!.path.hasSuffix("/lyrics"))
            return (200, "data: {\"type\":\"metadata\"}\n\n" +
                    #"data: {"type":"provider","candidate":{"lyrics":{"format":"lrc","content":"[00:01]Test"}}}"#)
        }
        let timed = try await api.lyrics(song)
        precondition(timed.first?.time == 1 && timed.first?.text == "Test")
        Stub.reply = { req in
            if req.url?.host == "lrclib.net" {
                return (200, #"[{"trackName":"Трек","artistName":"Artist","duration":90,"syncedLyrics":" [00:01,50]One\n[00:03.5]Two"}]"#)
            }
            return (200, #"data: {"candidate":{"lyrics":{"format":"plain","content":"One\nTwo"}}}"#)
        }
        let synced = try await api.syncedText(song, duration: 90)
        precondition(Lyric.timed(synced))
        for (time, index) in [(1.0,nil as Int?), (2,0), (4,1), (4,1), (2.5,0)] {
            precondition(Lyric.active(synced, at: time, offset: 0.5) == index)
        }
        let different = try await api.syncedText(song, duration: 150)
        precondition(!Lyric.timed(different))
        print("PASS: timed fallback, playback position, pause, reverse seek, offset and duration mismatch")
        Stub.reply = { req in
            precondition(req.url!.absoluteString.contains("durationMs=92000"))
            return (200, #"data: {"candidate":{"lyrics":{"format":"plain","content":"One\nTwo"}}}"# + "\n\n" +
                    #"data: {"candidate":{"matchedTrack":{"durationMs":94000},"lyrics":{"format":"lrc","content":"[00:02]One\n[00:07]Two"}}}"#)
        }
        let preferred = try await api.syncedText(song, duration: 92)
        precondition(preferred.map(\.time) == [2, 7])
        precondition(Lyric.active(preferred, at: 7, offset: 0) == 1)
        precondition(Lyric.active(preferred, at: 0, offset: 0) == nil)
        Stub.reply = { req in
            if req.url!.host == "lrclib.net" { return (200, "[]") }
            return (200, #"data: {"candidate":{"matchedTrack":{"durationMs":165000},"lyrics":{"format":"lrc","content":"[00:02]One\n[00:04]Two"}}}"#)
        }
        let longCut = try await api.syncedText(song, duration: 92)
        precondition(longCut.map(\.text) == ["One", "Two"] && longCut.allSatisfy { $0.time == nil })
        Stub.reply = { req in
            if req.url!.path.hasSuffix("/lyrics") { return (200, #"data: {"type":"done"}"#) }
            precondition(req.url!.path == "/v1/me/lyrics/search")
            return (200, #"{"candidate":{"lyrics":{"format":"plain","content":"[00:12]One\n[00:17]Two"}}}"#)
        }
        let secondTry = try await api.syncedText(song, duration: 92)
        precondition(secondTry.map(\.time) == [12, 17])
        print("PASS: new and legacy LAN, integer wire time, latest SSE candidate and recording length")
        var top = song
        top.playCount = 7
        precondition(TrackOrder.popular.before(top, song))

        Stub.reply = { _ in (200, "{\"items\":[{\"track\":\(json)}]}") }
        let popular = try await api.popular()
        precondition(popular == [song])

        Stub.reply = { req in
            precondition(req.value(forHTTPHeaderField: "Authorization") == "Bearer test")
            let last = req.url!.absoluteString.contains("cursor=next")
            let ids = last ? 199..<201 : 0..<200
            let items = ids.map { "{\"track\":\(json.replacingOccurrences(of: "yt:a/b", with: String($0)))}" }
            return (200, "{\"items\":[\(items.joined(separator: ","))],\"nextCursor\":\(last ? "null" : "\"next\"")}")
        }
        let likes = try await api.liked("test")
        precondition(likes.count == 201 && likes.last?.id == "200")

        for add in [true, false] {
            Stub.reply = { req in
                precondition(req.httpMethod == (add ? "PUT" : "DELETE"))
                precondition(req.url!.absoluteString.contains("yt%3Aa%2Fb"))
                return (204, "")
            }
            try await api.setLiked(song, value: add, token: "test")
        }

        for path in ["play", "play.m3u8"] {
            Stub.reply = { _ in (200, "{\"url\":\"https://\(Worker.host)/v1/stream/\(path)?title=test\"}") }
            let url = try await api.stream(song)
            precondition(url.lastPathComponent == path)
        }
        Stub.reply = { _ in (200, #"{"url":"https://example.org/v1/stream/play"}"#) }
        do { _ = try await api.stream(song); fatalError("Foreign host accepted") }
        catch let e as URLError { precondition(e.code == .badServerResponse) }

        Stub.reply = { _ in (401, "{}") }
        do { _ = try await api.liked("test"); fatalError("Missing auth error") }
        catch let e as ServiceError { precondition(e.status == 401) }
        print("PASS: search, popular, likes pagination, PUT, DELETE, progressive, HLS, foreign URL, 401")

        let a = likes[0], b = likes[1], c = likes[2]
        let added = Worker.newFavorites([b,a,b,c], excluding: [a.id])
        precondition(added == [b,c])
        Stub.reply = { req in
            precondition(req.httpMethod == "POST" && req.url!.path == "/v1/me/library/tracks")
            precondition(req.value(forHTTPHeaderField: "Authorization") == "Bearer test")
            return (201, #"{"added":2,"rejected":0}"#)
        }
        try await api.addFavorites(added, token: "test")
        Stub.reply = { _ in (201, #"{"added":1,"rejected":1}"#) }
        do { try await api.addFavorites(added, token: "test"); fatalError("Partial likes accepted") }
        catch is ServiceError {}
        var wave = PlaybackQueue()
        wave.start(likes, at: 198)
        precondition(wave.waveExclusions.count == 150 && wave.waveExclusions.first == "198")
        precondition(wave.appendUnique([a, b, song, song]) && wave.tracks.count == likes.count + 1)
        precondition(!wave.appendUnique([a, song]) && wave.current == likes[198])
        print("PASS: ordered likes import, partial writes and wave deduplication")
        var queue = PlaybackQueue()
        var transfer = PlaybackQueue()
        let many = (0..<620).map { recording("sc:\($0)", "Song \($0)", 100000) }
        let local = recording("file:only-here", "Local", 100000)
        transfer.start([local] + many, at: 601)
        let large = transfer.handoff()!
        precondition(large.songs.count == 500 && large.songs[large.index].id == "sc:600")
        transfer.start([song, local, song] + Array(many.prefix(100)), at: 2)
        let duplicate = transfer.handoff()!
        precondition(duplicate.index == 1 && duplicate.songs.count == 102 && duplicate.songs[1] == song)
        transfer.index = 1
        precondition(transfer.handoff() == nil)
        queue.start([a,b,c], at: 0)
        precondition(queue.secondUpcoming == c)
        queue.repeatMode = .one
        precondition(queue.secondUpcoming == nil)
        queue.start([a,b,c], at: 1)
        queue.repeatMode = .all
        precondition(queue.secondUpcoming == a)
        queue.repeatMode = .off
        precondition(queue.secondUpcoming == nil)
        print("PASS: second upcoming track and repeat boundaries")
        queue.move(0, to: 2)
        precondition(queue.current == b && queue.index == 0)
        queue.remove(0)
        precondition(queue.tracks.count == 3)
        queue.shuffle()
        queue.add(song, next: true)
        precondition(queue.current == b && queue.tracks[queue.next!] == song)
        queue.remove(1)
        queue = try JSONDecoder().decode(PlaybackQueue.self, from: JSONEncoder().encode(queue))
        queue.shuffle()
        precondition(queue.tracks == [b,c,a] && queue.current == b)
        queue.move(0, to: 2)
        precondition(queue.current == b && queue.next == nil)
        queue.repeatMode = .all
        precondition(queue.next == 0)

        let lines = Lyric.parse("[ar:Test]\n[offset:200]\n[01:05.20][00:01.2]<00:01.2>abc\n[00:60]no", synced: true)
        precondition(lines.map(\.time) == [1, 65] && lines.map(\.text) == ["abc","abc"])
        precondition(Lyric.parse("one\ntwo", synced: false).last?.time == nil)
        for ip in ["10.0.0.2", "172.31.0.9", "192.168.1.35"] { precondition(PrivateAddress.socket(ip)?.port == 45789) }
        for ip in ["127.0.0.1", "example.org", "172.32.0.1", "10.0.00.1", "192.168.1.2/path", "10.1.2.300"] {
            precondition(PrivateAddress.socket(ip) == nil)
        }
        let id = String(repeating: "a", count: 22)
        precondition(SpotifyList.id("https://open.spotify.com/playlist/\(id)?si=x") == "sp:playlist:" + id)
        precondition(SpotifyList.id("https://example.org/playlist/\(id)") == nil)

        Stub.reply = { req in
            precondition(req.httpMethod == "POST" && req.url!.path.hasSuffix("/wave"))
            return (200, "{\"items\":[\(json),\(json)]}")
        }
        precondition(PlaylistLink.id("https://music.youtube.com/playlist?list=PLabcdEFGhi-9&si=q") == "PLabcdEFGhi-9")
        precondition(PlaylistLink.id("https://youtube.com.example.org/playlist?list=PLabcdEFGhi-9") == nil)
        precondition(PlaylistLink.id("https://youtube.com/playlist?list=PLabc%2Fdefghi") == nil)
        let fresh = try await api.batch(.calm, excluding: [], token: "test")
        let skipped = try await api.batch(.calm, excluding: [song.id], token: "test")
        precondition(fresh == [song] && skipped.isEmpty)
        Stub.reply = { _ in (200, "{\"items\":[{\"id\":\"entry\",\"track\":\(json)}],\"nextCursor\":\"abc\"}") }
        let entries = try await api.entries("list", token: "test")
        Stub.reply = { req in
            precondition(req.value(forHTTPHeaderField: "Authorization") == "Bearer test")
            return (200, "{\"playlist\":{\"id\":\"list\",\"title\":\"Updated\"},\"items\":[{\"id\":\"entry\",\"track\":\(json)}],\"nextCursor\":\"abc\"}")
        }
        let (metadata, songs) = try await api.playlistDetails("list", token: "test")
        precondition(metadata?.label == "Updated" && songs.first?.id == "entry")
        let history = try await api.history("test", cursor: nil)
        precondition(entries.first?.id == "entry" && history.nextCursor == "abc")
        Stub.reply = { req in
            precondition(req.httpMethod == "POST" && req.url!.path.hasSuffix("/tracks"))
            return (200, #"{"added":1}"#)
        }
        try await api.add([song], to: "list", token: "test")
        do { try await api.add([song, song], to: "list", token: "test"); fatalError("Partial add accepted") }
        catch is ServiceError {}
        print("PASS: queue edits, shuffle, restoration, repeat, lyrics, LAN, Spotify links, wave, playlists, history")

        let suite = "vasyan-tests-" + UUID().uuidString
        let defaults = UserDefaults(suiteName: suite)!
        defer { defaults.removePersistentDomain(forName: suite) }
        precondition(ListeningPolicy.enabled("one", defaults: defaults))
        defaults.set(false, forKey: "history.one")
        precondition(!ListeningPolicy.enabled("one", defaults: defaults) && ListeningPolicy.enabled("two", defaults: defaults))
        ListeningPolicy.resume("one", defaults: defaults)
        precondition(ListeningPolicy.enabled("one", defaults: defaults))
        print("PASS: default history, explicit opt-out, account isolation and resume")

        let scLink = "https://soundcloud.com/arches-632262993/three-days-prod-b4nditskiy-mp3"
        precondition(SoundCloud.path(scLink + "?si=private") == "/arches-632262993/three-days-prod-b4nditskiy-mp3")
        for invalid in ["https://soundcloud.com.example.org/a/b", "http://soundcloud.com/a/b",
                        "https://user@soundcloud.com/a/b", "https://soundcloud.com/a/%2F", scLink + "/private"] {
            precondition(SoundCloud.path(invalid) == nil)
        }
        let scHTML = """
        <script id="__NEXT_DATA__" type="application/json">
        {"props":{"pageProps":{"trackUrn":"soundcloud:tracks:2133245550","initialStoreState":{"entities":{
          "searchResultsCollections":{"sounds:q":{"data":{"collection":[{"id":"soundcloud:tracks:1"},{"id":"soundcloud:tracks:2133245550"}]}}},
          "users":{"user":{"data":{"id":42,"username":"yarche"}}},
          "tracks":{"soundcloud:tracks:1":{"data":{"id":1,"title":"Preview","policy":"SNIP","user":"user"}},
                    "soundcloud:tracks:2133245550":{"data":{"id":2133245550,"title":"three days","duration":109473,"user":"user","policy":"MONETIZE"}}}
        }}}}}
        </script>
        """
        let profileURL = URL(string: "https://audiomack.com/artist/songs")!
        precondition(Audiomack.localizedURL("/uk/artist/songs", original: profileURL)?.absoluteString == "https://audiomack.com/uk/artist/songs")
        for bad in ["https://other.example/uk/artist/songs", "/uk/other/songs", "/uk/artist/songs?key=private", "//other.example/uk/artist/songs"] {
            precondition(Audiomack.localizedURL(bad, original: profileURL) == nil)
        }
        let entry: [String: Any] = [
            "id": "43", "title": "Song", "artistName": "Artist", "artistHref": "/artist",
            "uploadedBy": ["name": "Artist", "slug": "artist", "verificationStatus": "yes", "accountType": "artist"],
            "type": "song", "status": "complete", "duration": 100, "secondsUntilRelease": -20,
            "isPremiumOnly": false, "isGeoLocked": false, "isBlockedInUserCountry": false, "isPrivate": false
        ]
        let restricted = entry.merging(["id": "44", "isPremiumOnly": true]) { _, new in new }
        let record = try JSONSerialization.data(withJSONObject: [0,0,0,["highlights": [entry,restricted], "topSongs": [entry]]] as [Any])
        let chunk = try JSONSerialization.data(withJSONObject: [1, "1:" + String(decoding: record, as: UTF8.self)] as [Any])
        let html = "<script>self.__next_f.push(" + String(decoding: chunk, as: UTF8.self) + ")</script>"
        let releases = try Audiomack.parse(Data(html.utf8), artist: "artist")
        precondition(releases.map(\.id) == ["am:43"] && Audiomack.confirmed(releases[0], pinned[0]))
        precondition(!Audiomack.confirmed(releases[0], recording("sc:123","Song (Live)", 100000)))
        print("PASS: verified Audiomack metadata, language redirects and restricted releases")
        let albumURL = "https://soundcloud.com/yarche/sets/example"
        let albumID = SoundCloud.albumID(albumURL + "?si=private")!
        precondition(SoundCloud.albumID(albumURL + "?secret_token=private") == nil)
        precondition(SoundCloud.albumID("https://soundcloud.com.bad/yarche/sets/example") == nil)
        let albumsHTML = """
        <script id="__NEXT_DATA__">
        {"props":{"pageProps":{"initialStoreState":{"entities":{
          "searchResultsCollections":{"albums:q":{"data":{"collection":[{"id":"soundcloud:playlists:9"}]}}},
          "playlists":{"soundcloud:playlists:9":{"data":{"is_album":true,"title":"Example","public":true,
                "id":9,"sharing":"public","user":"soundcloud:users:42","permalink_url":"\(albumURL)",
                "tracks":["soundcloud:tracks:2133245550","soundcloud:tracks:1"]}}},
          "users":{"soundcloud:users:42":{"data":{"id":42,"username":"yarche"}}},
          "tracks":{"soundcloud:tracks:1":{"data":{"id":1,"title":"Preview","policy":"SNIP","sharing":"public","public":true,"user":"soundcloud:users:42"}},
                    "soundcloud:tracks:2133245550":{"data":{"id":2133245550,"title":"three days","duration":109473,
                    "media":{"transcodings":[{"format":{"protocol":"cbc-encrypted-hls"}},{"format":{"protocol":"ctr-encrypted-hls"}}]},
                    "user":"soundcloud:users:42","policy":"MONETIZE","sharing":"public","public":true}}}
        }}}}}
        </script>
        """
        Stub.reply = { req in
            precondition(req.url?.host == "m.soundcloud.com" && req.value(forHTTPHeaderField: "Authorization") == nil)
            precondition(!req.url!.absoluteString.contains("private"))
            return (200, albumsHTML)
        }
        let albums = try await SoundCloud.albums("q", http: api.http)
        let album = try await api.details(albumID, kind: .album)
        precondition(albums.first?.id == albumID && albums.first?.tracks == nil)
        precondition(album.tracks?.map(\.id) == ["sc:2133245550"] && album.tracks?.first?.album?.id == albumID)
        precondition(album.tracks?.first?.encryptedOnlyOnSoundCloud == true)
        let mixed = albumsHTML.replacingOccurrences(of: "ctr-encrypted-hls", with: "hls")
        Stub.reply = { _ in (200, mixed) }
        let mixedAlbum = try await api.details(albumID, kind: .album)
        precondition(mixedAlbum.tracks?.first?.encryptedOnlyOnSoundCloud == false)
        print("PASS: native SoundCloud albums, ordering and preview exclusion")
        let autocomplete = "/api/bcsearch_public_api/1/autocomplete_elastic"
        let pagesJSON = """
        {"auto":{"results":[
            {"type":"t","name":"Three Days (Remix)","band_name":"Yarche","item_url_path":"https://yarche.bandcamp.com/track/remix"},
            {"type":"a","name":"Three Days","band_name":"Yarche","item_url_path":"https://yarche.bandcamp.com/album/three-days"},
            {"type":"t","name":"Three Days","band_name":"Yarche","item_url_path":"https://yarche.bandcamp.com.evil.test/track/three-days"},
            {"type":"t","name":"Three Days","band_name":"Yarche","item_url_path":"https://yarche.bandcamp.com/track/three-days?ref=discard","img":"https://evil.test/image.jpg"},
            {"type":"t","name":"Three Days","band_name":"Yarche","item_url_path":"https://yarche.bandcamp.com/track/three-days"},
            {"type":"t","name":"Three Days","band_name":"Other","item_url_path":"https://other.bandcamp.com/track/three-days"}
        ]}}
        """
        Stub.reply = { req in
            precondition(req.value(forHTTPHeaderField: "Authorization") == nil)
            if req.url!.path == autocomplete {
                precondition(req.url?.host == Bandcamp.host && req.httpMethod == "POST")
                precondition(!req.httpShouldHandleCookies && req.value(forHTTPHeaderField: "Cookie") == nil)
                precondition(req.url?.query == nil && req.timeoutInterval <= 4)
                return (200, pagesJSON)
            }
            if req.url!.path == "/v1/catalog/bandcamp" { return (200, #"{"items":[]}"#) }
            if req.url!.host == "m.soundcloud.com" {
                precondition(!req.url!.absoluteString.contains("private"))
                return (200, scHTML)
            }
            if req.url!.absoluteString.contains("spotify") { return (502, "{}") }
            return (200, #"{"items":[{"id":"yt:1","type":"track","title":"3 Days","artists":[]}]}"#)
        }
        let sc = try await api.results("three days yarche", kind: .all, source: .combined)
        let link = try await api.results(scLink + "?si=private", kind: .track, source: .combined)
        precondition(sc.unavailable == ["Spotify"] && sc.songs.map(\.id) == ["sc:2133245550", "yt:1"])
        precondition(sc.pages.count == 3 && link.pages.isEmpty)
        let first = sc.pages[0]
        precondition(first.url.absoluteString == "https://yarche.bandcamp.com/track/three-days" && first.image == nil)
        precondition(BandcampPage.match(sc.songs[0], in: sc.pages) == first)
        precondition(BandcampPage.match(sc.songs[0], in: Array(sc.pages.dropFirst())) == nil)
        precondition(BandcampPage.match(sc.songs[0], in: [first, first]) == nil)
        precondition(link.songs.count == 1 && link.songs[0] == sc.songs[0] && link.songs[0].durationMs == 109473)
        let artistResults = try await api.results("yarche", kind: .artist, source: .soundCloud)
        precondition(artistResults.songs.isEmpty && artistResults.hits.first?.item?.id == "sc:user:42")
        let page = SoundCloud.profile(id: "sc:user:42", name: "yarche", songs: sc.songs + link.songs)
        precondition(page.tracks?.map(\.id) == ["sc:2133245550"])
        precondition(SoundCloud.profile(id: "sc:user:43", name: "yarche", songs: sc.songs).tracks?.isEmpty == true)
        print("PASS: SoundCloud recording, private parameters, partial provider failure and public link")

        let collection = Bandcamp(username: "fan+test", password: "example-secret")
        let standard = Stub.reply
        Stub.reply = { req in
            guard req.url?.path == "/v1/catalog/bandcamp" else { return standard(req) }
            precondition(req.url?.host == Worker.host && req.timeoutInterval <= 4)
            precondition(req.value(forHTTPHeaderField: "Authorization") == nil)
            precondition(URLComponents(url: req.url!, resolvingAgainstBaseURL: false)?.queryItems ==
                         [URLQueryItem(name: "q", value: "three days yarche")])
            return (200, """
            {"items":[
              {"id":"bc0:same","type":"track","title":"three days","artists":[{"name":"yarche"}],"durationMs":109000},
              {"id":"bc0:release-2","type":"track","title":"three days acoustic","artists":[{"name":"yarche","id":""}],"durationMs":109000},
              {"id":"bc0:invalid/track","type":"track","title":"other","artists":[{"name":"yarche"}],"durationMs":109000},
              {"id":"bc0:short","type":"preview","title":"preview","artists":[{"name":"yarche"}],"durationMs":30000}
            ]}
            """)
        }
        var early = [String]()
        let publicSearch = try await api.results("three days yarche", kind: .track, source: .combined) { partial in
            early.append(contentsOf: partial.songs.map(\.id))
        }
        precondition(early.contains("sc:2133245550") && !early.contains("bc0:release-2"))
        precondition(publicSearch.songs.filter(\.publicBandcamp).map(\.id) == ["bc0:release-2"])
        Stub.reply = { req in req.url?.path == "/v1/catalog/bandcamp" ? (404, "{}") : standard(req) }
        let legacy = Worker(http: api.http)
        let olderWorker = try await legacy.results("three days yarche", kind: .all, source: .combined)
        precondition(olderWorker.songs == sc.songs && olderWorker.pages == sc.pages && !olderWorker.unavailable.contains("Bandcamp"))
        Stub.reply = { _ in fatalError("Do not retry an unsupported Worker route") }
        let skippedCatalog = try await legacy.bandcampTracks("other")
        let unsupported = try? await legacy.resolve(sc.songs[0], bandcamp: true)
        precondition(skippedCatalog.isEmpty && unsupported == nil)
        Stub.reply = { req in
            if req.url?.path == autocomplete || req.url?.path == "/v1/catalog/bandcamp" { return (429, "{}") }
            return standard(req)
        }
        let publicOutage = try await api.results("three days yarche", kind: .all, source: .combined)
        precondition(publicOutage.songs == sc.songs && publicOutage.pages.isEmpty && publicOutage.unavailable.filter { $0 == "Bandcamp" }.count == 1)
        print("PASS: public Bandcamp pages, strict matches, no login, independent of Worker")
        print("PASS: public Worker Bandcamp without account, independent results, exact deduplication and 429")
        Stub.reply = { req in
            guard req.url?.host == Bandcamp.host, req.url?.path != autocomplete else { return standard(req) }
            let url = req.url!
            precondition(url.path == "/api/subsonic/rest/search3.view" && req.timeoutInterval <= 4)
            precondition(!url.absoluteString.contains("example-secret") && url.absoluteString.contains("fan%2Btest"))
            precondition(req.value(forHTTPHeaderField: "Authorization") == nil)
            return (200, """
            {"subsonic-response":{"status":"ok","searchResult3":{"song":[
              {"id":5,"title":"three days","artist":"yarche","duration":109},
              {"id":"6","title":"three days live","artist":"yarche","duration":109},
              {"id":"7","title":"sample","artist":"yarche","duration":30,"isPreview":true}
            ]}}}
            """)
        }
        var partialIDs: [String] = []
        let combined = try await api.results("three days yarche", kind: .track, source: .combined,
                                             collection: collection) { partial in
            partialIDs.append(contentsOf: partial.songs.map(\.id))
        }
        precondition(partialIDs.contains("sc:2133245550"))
        precondition(combined.songs.filter { $0.id.hasPrefix("bc:") }.map(\.id) == ["bc:6"])
        Stub.reply = { req in req.url?.host == Bandcamp.host ? (503, "{}") : standard(req) }
        let outage = try await api.results("three days yarche", kind: .all, source: .combined, collection: collection)
        precondition(outage.songs == sc.songs && outage.unavailable.contains("Коллекция Bandcamp"))
        print("PASS: delayed Bandcamp, early results, recording deduplication, versions, preview and outage")

        // Two independent sessions backed by one account fixture.
        let second = Worker(http: URLSession(configuration: config))
        let event = Listen(listeningSessionId: "phone", trackId: song.id, trackSnapshot: song,
                           playedDurationMs: 89000, trackDurationMs: 90000, completionRate: 0.99,
                           completed: true, skipped: false, hasSeekBackward: true, loopCount: 1,
                           context: .init(type: "wave"))
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: folder) }
        try HistoryOutbox(folder: folder).enqueue(event)
        let reopened = HistoryOutbox(folder: folder)
        let pendingEvents = try reopened.files()
        precondition(pendingEvents.count == 1)
        let retried = try reopened.read(pendingEvents[0])
        precondition(retried.playbackSessionId == event.playbackSessionId &&
                     retried.listeningSessionId == event.listeningSessionId && retried.trackId == event.trackId)
        print("PASS: persisted listen ID, 500-track handoff and repeated tracks")
        var historyBody = ""
        Stub.reply = { req in
            let auth = req.value(forHTTPHeaderField: "Authorization")
            if req.url!.path.hasSuffix("/playback/events") {
                precondition(req.httpMethod == "POST" && auth == "Bearer phone")
                var bytes = Data()
                if let body = req.httpBody { bytes = body }
                else if let stream = req.httpBodyStream {
                    stream.open()
                    defer { stream.close() }
                    var buffer = [UInt8](repeating: 0, count: 8192)
                    while stream.hasBytesAvailable {
                        let count = stream.read(&buffer, maxLength: buffer.count)
                        if count <= 0 { break }
                        bytes.append(contentsOf: buffer.prefix(count))
                    }
                }
                var item = try! JSONSerialization.jsonObject(with: bytes) as! [String: Any]
                precondition(item["trackId"] as? String == song.id && item["loopCount"] as? Int == 1)
                item["id"] = "event"
                item["track"] = item["trackSnapshot"]
                historyBody = String(decoding: try! JSONSerialization.data(withJSONObject: ["items": [item]]), as: UTF8.self)
                return (204, "")
            }
            precondition(auth == "Bearer desktop")
            if req.url!.path.hasSuffix("/history") { return (200, historyBody) }
            if req.url!.path.hasSuffix("/daily-mixes") {
                precondition(req.url!.query == "refresh=1")
                return (200, #"{"items":[{"id":"m","title":"My mix","tracks":[{"id":"mix","title":"Mix","artists":[]}]}]}"#)
            }
            if req.url!.path.hasSuffix("/wave") {
                return (200, #"{"seedLabel":"Бесконечный поток под твоё настроение","items":[]}"#)
            }
            return (200, "{\"items\":[null,{\"track\":{}},{\"track\":\(json)}]}")
        }
        try await api.record(event, token: "phone")
        let syncedPlays = try await second.history("desktop", cursor: nil).items
        precondition(syncedPlays.first?.track == song && syncedPlays.first?.completed == true && syncedPlays.first?.loopCount == 1)
        let partial = try await second.liked("desktop")
        precondition(partial == [song])
        let daily = try await second.mixes("desktop", refresh: true)
        let blocked = Entry(id: "skip", track: b, addedAt: nil, skipped: true)
        let profile = Taste(likes: [a], history: [blocked] + syncedPlays)
        let picks = profile.select([b,c,song], mood: .all, mixes: daily, excluding: [])
        precondition(!picks.contains(b) && picks.contains(song) && picks.contains { $0.id == "mix" })
        precondition(profile.select([a,b,c,song], mood: .discover, mixes: daily, excluding: []) == [c])
        precondition(profile.select([a,b,c,song], mood: .calm, mixes: daily, excluding: [a.id, song.id]) == [c])
        precondition(Taste(likes: [], history: []).select([c], mood: .all, mixes: daily, excluding: []).isEmpty)
        do { _ = try await second.batch(.all, excluding: [], token: "desktop"); fatalError("Popular fallback") }
        catch is ServiceError {}
        print("PASS: two-session history fixture, repeats, skips, likes, mix refresh, empty and fallback wave")

    }
}
