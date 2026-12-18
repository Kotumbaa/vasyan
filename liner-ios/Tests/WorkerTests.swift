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
        client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: Data(body.utf8))
        client?.urlProtocolDidFinishLoading(self)
    }
    override func stopLoading() {}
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
        queue.start([a,b,c], at: 1)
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
          "users":{"user":{"data":{"username":"yarche"}}},
          "tracks":{"soundcloud:tracks:1":{"data":{"id":1,"title":"Preview","policy":"SNIP","user":"user"}},
                    "soundcloud:tracks:2133245550":{"data":{"id":2133245550,"title":"three days","duration":109473,"user":"user","policy":"MONETIZE"}}}
        }}}}}
        </script>
        """
        Stub.reply = { req in
            precondition(req.value(forHTTPHeaderField: "Authorization") == nil)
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
        precondition(link.songs.count == 1 && link.songs[0] == sc.songs[0] && link.songs[0].durationMs == 109473)
        print("PASS: SoundCloud recording, private parameters, partial provider failure and public link")

        // Two independent sessions backed by one account fixture.
        let second = Worker(http: URLSession(configuration: config))
        let event = Listen(listeningSessionId: "phone", trackId: song.id, trackSnapshot: song,
                           playedDurationMs: 89000, trackDurationMs: 90000, completionRate: 0.99,
                           completed: true, skipped: false, hasSeekBackward: true, loopCount: 1,
                           context: .init(type: "wave"))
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
