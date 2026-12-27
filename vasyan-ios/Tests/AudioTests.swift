import AVFoundation

private final class StreamStub: URLProtocol {
    static var routes = [String: (Int, String)]()
    static var media: Data?
    static var bandcampReply: (Int, String) = (404, "{}")
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() {
        let url = request.url!
        precondition(request.value(forHTTPHeaderField: "Authorization") == nil)
        precondition([Worker.host, Bandcamp.host, "www.youtube.com", "music.youtube.com"].contains(url.host))
        if url.host == Bandcamp.host, url.path.hasSuffix("/stream.view"), let media = Self.media {
            let response = HTTPURLResponse(url: url, statusCode: 200, httpVersion: nil,
                                           headerFields: ["Content-Type": "audio/wav"])!
            client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
            client?.urlProtocol(self, didLoad: media)
            client?.urlProtocolDidFinishLoading(self)
            return
        }
        let fields = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems ?? []
        let bandcamp = fields.contains(URLQueryItem(name: "source", value: "bandcamp"))
        if bandcamp {
            precondition(url.host == Worker.host && url.path == "/v1/stream/resolve")
            precondition(fields.contains(URLQueryItem(name: "artist", value: "Singer")))
            precondition(fields.contains(URLQueryItem(name: "title", value: "A Song")))
            precondition(fields.contains { $0.name == "durationMs" && Double($0.value ?? "") == 180000 })
        }
        guard let (code, body) = bandcamp ? Self.bandcampReply : Self.routes[url.path]
        else { fatalError("Unexpected source \(url.path)") }
        let response = HTTPURLResponse(url: url, statusCode: code, httpVersion: nil, headerFields: nil)!
        client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: Data(body.utf8))
        client?.urlProtocolDidFinishLoading(self)
    }
    override func stopLoading() {}
}

@main struct AudioTests {
    @MainActor static func main() async throws {
        var attempt = StartupMeasurement(started: 10, next: true)
        attempt.resolved = 10.1
        attempt.retry()
        precondition(attempt.resolved == nil)
        attempt.resolved = 10.4
        attempt.path = .network
        precondition(attempt.report(.started, at: 10.8) ==
            "status=started path=network next=true retries=1 resolve_ms=400 total_ms=800")
        for flags in 0..<16 {
            let target = StartupMeasurement.bufferSeconds(local: flags & 1 != 0,
                constrained: flags & 2 != 0, expensive: flags & 4 != 0, hls: flags & 8 != 0)
            precondition(target == (flags == 0 ? 2 : 0))
        }
        for width: CGFloat in [242,315,352] {
            for i in 0..<10 {
                precondition(BandScale.index(width * (CGFloat(i) + 0.5) / 10, width: width) == i)
            }
        }
        for n in -24...24 {
            let db = Float(n) * 0.5
            precondition(BandScale.gain(BandScale.y(db, height: 192), height: 192) == db)
        }
        precondition(BandScale.gain(-10, height: 192) == 12 && BandScale.gain(200, height: 192) == -12)
        let a = Worker.Stream(url: URL(string: "https://example.org/a")!, loudnessDb: nil)
        let b = Worker.Stream(url: URL(string: "https://example.org/b")!, loudnessDb: nil)
        let fast = try await AudioSource.firstStream(direct: { a }, relay: { b })
        let started = ContinuousClock.now
        let slow = try await AudioSource.firstStream(direct: {
            try await Task.sleep(for: .seconds(2)); return a
        }, relay: { b })
        print("Synthetic slow primary, instant fallback:", started.duration(to: .now))
        let failed = try await AudioSource.firstStream(delay: .milliseconds(5),
            direct: { throw URLError(.badServerResponse) }, relay: { b })
        precondition(fast.url == a.url && slow.url == b.url && failed.url == b.url && failed.alternateFailed && !slow.alternateFailed)
        print("PASS: band selection, ±12 dB, half-step round-trip and automatic source")
        precondition(Sound.presets.count == 24 && Sound.presets.allSatisfy {
            $0.1.count == 10 && $0.1.allSatisfy { abs($0) <= 12 }
        })
        let hls = "#EXTM3U\n#EXTINF:1,\nhttps://\(Worker.host)/v1/stream/seg?u=x\n#EXT-X-ENDLIST"
        precondition((try? MediaFile.segments(hls).count) == 1)
        let mp4 = hls.replacingOccurrences(of: "#EXTINF", with: "#EXT-X-MAP:URI=\"https://\(Worker.host)/v1/stream/seg?u=init\"\n#EXTINF")
        precondition((try? MediaFile.segments(mp4).count) == 2)
        precondition((try? MediaFile.segments(mp4.replacingOccurrences(of: "u=init", with: "u=init\",BYTERANGE=\"1"))) == nil)
        for bad in [hls + "\n#EXT-X-KEY", hls.replacingOccurrences(of: Worker.host, with: "example.org"),
                    hls.replacingOccurrences(of: "#EXT-X-ENDLIST", with: "")] {
            precondition((try? MediaFile.segments(bad)) == nil)
        }
        let reply = #"{"playabilityStatus":{"status":"OK"},"streamingData":{"adaptiveFormats":[{"mimeType":"audio/mp4","url":"https://r.googlevideo.com/videoplayback"}]}}"#
        let country = #"{"playabilityStatus":{"status":"UNPLAYABLE","reason":"The uploader has not made this video available in your country"}}"#
        let blocked = #"{"playabilityStatus":{"status":"UNPLAYABLE","reason":"It was blocked due to the claimed content by the publisher."}}"#
        for (body, expected) in [(country, AudioSource.DirectFailure.region), (blocked, .rights),
                                  (#"{"playabilityStatus":{"status":"LOGIN_REQUIRED"}}"#, .login),
                                  (#"{"playabilityStatus":{"status":"ERROR"}}"#, .request),
                                  (#"{"playabilityStatus":{"status":"OK"}}"#, .noAudio),
                                  (#"{"playabilityStatus":{"status":"UNPLAYABLE","reason":"private-test-string"}}"#, .unavailable)] {
            do { _ = try AudioSource.direct(Data(body.utf8)); preconditionFailure("Expected failed status") }
            catch let failure as AudioSource.DirectFailure {
                precondition(failure == expected && !failure.localizedDescription.contains("private-test-string"))
            }
        }
        precondition((try? AudioSource.direct(Data(reply.utf8))) != nil)
        precondition((try? AudioSource.direct(Data(reply.replacingOccurrences(of: "OK", with: "LOGIN_REQUIRED").utf8))) == nil)
        precondition((try? AudioSource.direct(Data(reply.replacingOccurrences(of: ".com/", with: ".com.evil.test/").utf8))) == nil)
        precondition(AudioSource.video("yt:abcdefghijk") == "abcdefghijk" && AudioSource.video("sp:abcdefgh") == nil)
        func candidate(_ id: String, _ title: String, _ length: Double, artist: String = "Singer") -> Track {
            Track(id: id, title: title, artists: [.init(id: nil, name: artist)], durationMs: length,
                  album: nil, cover: nil, explicit: nil, audioVariant: nil, type: nil)
        }
        let imported = candidate("sp:abc", "A Song", 180000)
        let albumTrack = candidate("abcdefghijk", "A Song", 117000)
        let savedTrack = candidate("sc:123", "A SONG", 116721)
        precondition(AudioSource.canUseSavedCopy(savedTrack, for: albumTrack))
        precondition(AudioSource.canUseSavedCopy(albumTrack, for: savedTrack))
        precondition(!AudioSource.canUseSavedCopy(candidate("sc:123", "A Song (Live)", 116721), for: albumTrack))
        precondition(!AudioSource.canUseSavedCopy(candidate("sc:123", "A Song", 116721, artist: "Other"), for: albumTrack))
        precondition(!AudioSource.canUseSavedCopy(candidate("sc:123", "A Song", 119001), for: albumTrack))
        precondition(!AudioSource.canUseSavedCopy(candidate("zzzzzzzzzzz", "A Song", 117000), for: albumTrack))
        func onAlbum(_ id: String, _ album: String) -> Track {
            Track(id: id, title: albumTrack.title, artists: albumTrack.artists, durationMs: 117000,
                  album: .init(id: album, title: "Test"), cover: nil, explicit: false, audioVariant: nil, type: "track")
        }
        precondition(AudioSource.canUseSavedCopy(onAlbum("aaaaaaaaaaa", "one"), for: onAlbum("bbbbbbbbbbb", "one")))
        precondition(!AudioSource.canUseSavedCopy(onAlbum("aaaaaaaaaaa", "one"), for: onAlbum("bbbbbbbbbbb", "two")))
        let videos = [
            candidate("aaaaaaaaaaa", "A Song - Singer (Cover) (Lyrics)", 180000, artist: "Channel"),
            candidate("bbbbbbbbbbb", "A Song - Other (Lyrics)", 180000, artist: "Channel"),
            candidate("ccccccccccc", "Singer - A Song (Lyrics)", 190000, artist: "Channel"),
        ]
        precondition(AudioSource.matchLyricVideo(imported, among: videos) == nil)
        let lyric = candidate("ddddddddddd", "A Song - Singer (Lyrics)", 181000, artist: "Channel")
        precondition(AudioSource.matchLyricVideo(imported, among: videos + [lyric]) == lyric.id)
        let longer = candidate("eeeeeeeeeee", "Singer - A Song (Lyrics)", 185849, artist: "Channel")
        precondition(AudioSource.matchLyricVideo(imported, among: [longer]) == longer.id)
        precondition(AudioSource.matchLyricVideo(imported, among: [longer, lyric]) == lyric.id)
        let unrelated = [candidate("aaaaaaaaaaa", "A Song (Remix)", 180000),
                         candidate("bbbbbbbbbbb", "A Song - Live", 180000),
                         candidate("ccccccccccc", "A Song", 180000, artist: "Other"),
                         candidate("ddddddddddd", "A Song", 200000),
                         candidate("ggggggggggg", "A Song", 189000),
                         candidate("eeeeeeeeeee", "Different", 180000),
                         candidate("fffffffffff", "A Song About Time", 180000)]
        precondition(AudioSource.match(imported, among: unrelated) == nil)
        let choices = unrelated + [candidate("ffffffffff1", "A Song", 184000),
                                   candidate("ffffffffff2", "A SONG", 181000)]
        precondition(AudioSource.match(imported, among: choices) == "ffffffffff2")
        precondition(AudioSource.match(candidate("sc:123", "A song (Live)", 180000), among: choices) == "bbbbbbbbbbb")
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [StreamStub.self]
        let api = Worker(http: URLSession(configuration: config))
        StreamStub.routes = ["/v1/stream/resolve": (502, #"{"code":"STREAM_UNAVAILABLE","message":"Unable to resolve relay stream (sc:matching-recording-unavailable)."}"#)]
        do {
            _ = try await api.resolve(albumTrack)
            preconditionFailure("Expected failed relay")
        } catch let failure as ServiceError {
            precondition(failure.status == 502 && failure.message.contains("Трек найден"))
        }
        StreamStub.routes["/v1/stream/resolve"] = (502, #"{"code":"STREAM_UNAVAILABLE","message":"Unable to resolve relay stream (sc:id-no-playable)."}"#)
        StreamStub.routes["/youtubei/v1/player"] = (200, country)
        for relayFirst in [false, true] {
            do {
                _ = try await AudioSource.resolve(candidate("ggggggggggg", "A Song", 180000),
                                                  source: .automatic, worker: api, preferRelay: relayFirst)
                preconditionFailure("Failed sources must not return a stream")
            } catch let failure as AudioSource.DirectFailure { precondition(failure == .region) }
        }
        print("PASS: structured availability, playback failure priority and album identity")
        let workerRoute = (200, "{\"url\":\"https://\(Worker.host)/v1/stream/play\"}")
        StreamStub.routes = ["/v1/stream/resolve": workerRoute]
        let workerOnly = try await AudioSource.resolve(imported, source: .worker, worker: api)
        precondition(workerOnly.url.host == Worker.host)
        let cooldown = try await AudioSource.resolve(choices.last!, source: .automatic, worker: api, preferRelay: true)
        precondition(cooldown.url.host == Worker.host)
        let sc = candidate("sc:123", "A Song", 180000)
        let preferredSC = try await AudioSource.resolve(sc, source: .automatic, worker: api)
        precondition(preferredSC.url.host == Worker.host)
        let results = try JSONEncoder().encode(["items": choices])
        StreamStub.routes = ["/youtubei/v1/search": (503, "{}"), "/v1/catalog/search": (200, String(decoding: results, as: UTF8.self)),
                             "/youtubei/v1/player": (200, reply), "/v1/stream/resolve": (502, "{}")]
        let matched = try await AudioSource.resolve(imported, source: .automatic, worker: api)
        let alternateSC = try await AudioSource.resolve(sc, source: .automatic, worker: api)
        precondition(matched.url.host == "r.googlevideo.com" && alternateSC.url == matched.url)
        StreamStub.routes["/v1/stream/resolve"] = workerRoute
        let afterRelay = try await AudioSource.resolve(sc, source: .automatic, worker: api, excluding: .relay)
        let afterDirect = try await AudioSource.resolve(choices.last!, source: .automatic, worker: api, excluding: .direct)
        precondition(afterRelay.url.host == "r.googlevideo.com" && afterDirect.url.host == Worker.host)
        let strict = try? await AudioSource.resolve(sc, source: .worker, worker: api, excluding: .relay)
        precondition(strict == nil)
        StreamStub.routes["/youtubei/v1/player"] = (403, "{}")
        StreamStub.routes["/v1/stream/resolve"] = workerRoute
        let fallback = try await AudioSource.resolve(imported, source: .automatic, worker: api)
        precondition(fallback.url.host == Worker.host)
        print("PASS: Worker-only mode, Spotify matching, SoundCloud priority and HTTP 403 fallback")
        var urls = StreamCache()
        let collection = Bandcamp(username: "fan", password: "example-secret")
        let bc = candidate("bc:123", "A Song", 180000)
        let native = try await AudioSource.resolve(bc, source: .automatic, worker: api, collection: collection)
        precondition(native.url.host == Bandcamp.host && native.url.path == "/api/subsonic/rest/stream.view")
        precondition(!native.url.absoluteString.contains("example-secret"))
        urls.store(native, for: bc.id)
        precondition(urls.lookup(bc.id) == nil)
        let back = try await AudioSource.resolve(bc, source: .automatic, worker: api,
                                                 excluding: .collection, collection: collection)
        precondition(back.url.host == Worker.host)
        StreamStub.routes["/v1/stream/resolve"] = (503, "{}")
        let path = "/api/subsonic/rest/search3.view"
        let versions = """
        {"subsonic-response":{"status":"ok","searchResult3":{"song":[
          {"id":"1","title":"A Song (Live)","artist":"Singer","duration":180},
          {"id":"2","title":"A Song","artist":"Singer","duration":210},
          {"id":"3","title":"A Song","artist":"Cover","duration":180}
        ]}}}
        """
        StreamStub.routes[path] = (200, versions)
        let miss = try? await AudioSource.resolve(imported, source: .automatic, worker: api, collection: collection)
        precondition(miss == nil)
        StreamStub.routes[path] = (200, versions.replacingOccurrences(of: "210", with: "181"))
        let replacement = try await AudioSource.resolve(imported, source: .automatic, worker: api, collection: collection)
        precondition(replacement.url.host == Bandcamp.host && replacement.url.query!.contains("id=2"))
        let retry = try await AudioSource.resolve(imported, source: .automatic, worker: api,
                                                  excluding: .direct, collection: collection)
        precondition(retry.url.host == Bandcamp.host && imported.id == "sp:abc")
        print("PASS: Bandcamp stream URL, both fallback directions, failed direct route and no exact match")
        let release = candidate("bc0:release-2", "A Song", 180000)
        let publicRoute = """
        {"source":"bandcamp","url":"https://\(Worker.host)/v1/stream/play?videoId=bc0%3Arelease-2",
         "recordingId":"bc0:release-2","mimeType":"audio/mpeg","isHls":false,"durationMs":180000}
        """
        StreamStub.bandcampReply = (200, publicRoute)
        let selected = try await AudioSource.resolve(release, source: .automatic, worker: api)
        let substituted = try await AudioSource.resolve(imported, source: .automatic, worker: api)
        let afterFailure = try await AudioSource.resolve(imported, source: .automatic, worker: api, excluding: .direct)
        precondition(AudioSource.Route(selected.url) == .bandcamp && substituted.url == selected.url)
        precondition(afterFailure.url == selected.url && imported.id == "sp:abc")
        urls.store(substituted, for: imported.id)
        precondition(urls.lookup(imported.id)?.url == selected.url)
        StreamStub.routes["/v1/stream/resolve"] = workerRoute
        let afterPublic = try await AudioSource.resolve(release, source: .automatic, worker: api, excluding: .bandcamp)
        precondition(AudioSource.Route(afterPublic.url) == .relay)
        for (original, invalid) in [("audio/mpeg","audio/preview"), ("180000","30000"),
                                    ("bc0%3Arelease-2","bc0%3Aother"), ("release-2","unrelated"),
                                    (Worker.host,"example.org"), ("videoId=","unknown=")] {
            StreamStub.bandcampReply = (200, publicRoute.replacingOccurrences(of: original, with: invalid))
            let rejected = try? await api.resolve(release, bandcamp: true)
            precondition(rejected == nil)
        }
        StreamStub.bandcampReply = (404, "{}")
        let afterMiss = try await AudioSource.resolve(release, source: .automatic, worker: api)
        precondition(AudioSource.Route(afterMiss.url) == .relay)
        print("PASS: public Bandcamp priority, Worker fallback, cache and malformed streams")
        let start = Date(timeIntervalSince1970: 10000)
        let relay = Worker.Stream(url: URL(string: "https://\(Worker.host)/v1/stream/play")!, loudnessDb: nil)
        urls.store(relay, for: "short", now: start)
        precondition(urls.lookup("short", now: start.addingTimeInterval(659)) != nil)
        precondition(urls.lookup("short", now: start.addingTimeInterval(660)) == nil)
        let signed = Worker.Stream(url: URL(string: "https://r.googlevideo.com/videoplayback?expire=10100")!, loudnessDb: nil)
        urls.store(signed, for: "expires", now: start)
        precondition(urls.lookup("expires", now: start) != nil)
        precondition(urls.lookup("expires", now: start.addingTimeInterval(41)) == nil)
        for i in 0..<50 { urls.store(relay, for: String(i)) }
        _ = urls.lookup("0")
        urls.store(relay, for: "50")
        precondition(urls.lookup("0") != nil && urls.lookup("1") == nil)
        urls.remove("0")
        precondition(urls.lookup("0") == nil)
        urls.directFailed(now: start)
        precondition(urls.preferRelayUntil == start.addingTimeInterval(300))
        print("PASS: recording selection, source cooldown, stream LRU and signed URL expiry")
        let fm = FileManager.default
        let dir = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try fm.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: dir) }
        // Serve a local, synthetic audio fixture through the authenticated stream route.
        let fixture = dir.appendingPathComponent("fixture.wav")
        do {
            let format = AVAudioFormat(standardFormatWithSampleRate: 44100, channels: 1)!
            let writer = try AVAudioFile(forWriting: fixture, settings: format.settings)
            let buffer = AVAudioPCMBuffer(pcmFormat: writer.processingFormat, frameCapacity: 44100)!
            buffer.frameLength = buffer.frameCapacity
            for i in 0..<44100 { buffer.floatChannelData![0][i] = Float(0.1 * sin(Double(i) * 0.1)) }
            try writer.write(from: buffer)
        }
        StreamStub.media = try Data(contentsOf: fixture)
        let received = try await MediaFile.fetch(replacement.url, http: api.http)
        defer { try? fm.removeItem(at: received) }
        let audio = try AVAudioFile(forReading: received)
        let pcm = AVAudioPCMBuffer(pcmFormat: audio.processingFormat, frameCapacity: 44100)!
        try audio.read(into: pcm)
        precondition(pcm.frameLength >= 43000 && abs(pcm.floatChannelData![0][4000]) > 0.001)
        StreamStub.media = nil
        print("PASS: synthetic Bandcamp stream through MediaFile and AVFoundation")
        let sample = dir.appendingPathComponent("sample.mp3")
        try Data(repeating: 0, count: 10).write(to: sample)
        let cache = AudioCache(folder: dir.appendingPathComponent("cache"))
        func song(_ id: String) -> Track {
            Track(id: id, title: id, artists: [], durationMs: nil, album: nil, cover: nil, explicit: nil, audioVariant: nil, type: nil)
        }
        func put(_ id: String) throws {
            try cache.save(sample, record: .init(song: song(id), db: 4, source: "Vasyan", owner: "one", ext: "mp3"), limit: 20)
            Thread.sleep(forTimeInterval: 0.01)
        }
        try put("a"); try put("b")
        precondition(cache.lookup(song("a"), owner: "one", source: .worker)?.loudnessDb == 4)
        try put("c")
        precondition(Set(cache.tracks(owner: "one", source: .worker).map(\.id)) == ["a","c"])
        precondition(cache.lookup(song("c"), owner: "two", source: .worker) == nil)
        precondition(cache.lookup(song("a"), owner: "one", source: .youtube) == nil)
        precondition(cache.lookup(song("a"), owner: "one", source: .automatic)?.loudnessDb == 4)
        precondition(cache.lookup(song("a"), owner: "two", source: .automatic) == nil)
        precondition(Set(cache.tracks(owner: "one", source: .automatic).map(\.id)) == ["a","c"])
        try cache.trim(0)
        precondition(cache.tracks(owner: "one", source: .worker).isEmpty && fm.fileExists(atPath: sample.path))
        print("Cache, source and HLS OK")
        if CommandLine.arguments.contains("--render") {
            let url = dir.appendingPathComponent("tone.caf")
            let f = AVAudioFormat(standardFormatWithSampleRate: 48000, channels: 2)!
            do {
                let file = try AVAudioFile(forWriting: url, settings: f.settings)
                let pcm = AVAudioPCMBuffer(pcmFormat: f, frameCapacity: 96000)!
                pcm.frameLength = pcm.frameCapacity
                for i in 0..<96000 {
                    let value = Float(0.2 * sin(2 * Double.pi * Double(i) / 48))
                    for ch in 0...1 { pcm.floatChannelData![ch][i] = value }
                }
                try file.write(from: pcm)
            }
            @MainActor func render(_ sound: Sound) throws -> (Double,Int) {
                let g = try AudioGraph(url)
                try g.engine.enableManualRenderingMode(.offline, format: f, maximumFrameCount: 1024)
                g.configure(sound, speed: 1, preserve: true)
                g.seek(0.1)
                try g.play()
                let b = AVAudioPCMBuffer(pcmFormat: f, frameCapacity: 1024)!
                var power = 0.0, crossings = 0, last: Float = 0
                for i in 0..<48 {
                    let result = try g.engine.renderOffline(1024, to: b)
                    precondition(result == .success)
                    if i < 10 { continue }
                    for j in 0..<Int(b.frameLength) {
                        let x = b.floatChannelData![0][j]
                        power += Double(x*x)
                        if last < 0 && x >= 0 { crossings += 1 }
                        last = x
                    }
                }
                g.stop()
                return (power,crossings)
            }
            let base = try render(Sound())
            var eq = Sound(); eq.enabled = true; eq.bands[5] = -12
            let cut = try render(eq), high = try render(Sound(shift: 12))
            precondition(base.0 > 1 && cut.0 < base.0 * 0.25 && abs(high.1 - 2 * base.1) < 50)
            print("EQ and pitch render OK", base, cut, high)
        }
    }
}
