import AVFoundation

private final class StreamStub: URLProtocol {
    static var routes = [String: (Int, String)]()
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() {
        let url = request.url!
        precondition(request.value(forHTTPHeaderField: "Authorization") == nil)
        precondition([Worker.host, "www.youtube.com"].contains(url.host))
        guard let (code, body) = Self.routes[url.path] else { fatalError("Unexpected source \(url.path)") }
        let response = HTTPURLResponse(url: url, statusCode: code, httpVersion: nil, headerFields: nil)!
        client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: Data(body.utf8))
        client?.urlProtocolDidFinishLoading(self)
    }
    override func stopLoading() {}
}

@main struct AudioTests {
    @MainActor static func main() async throws {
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
        let slow = try await AudioSource.firstStream(delay: .zero, direct: {
            try await Task.sleep(for: .seconds(2)); return a
        }, relay: { b })
        let failed = try await AudioSource.firstStream(delay: .milliseconds(5),
            direct: { throw URLError(.badServerResponse) }, relay: { b })
        precondition(fast.url == a.url && slow.url == b.url && failed.url == b.url)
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
        precondition((try? AudioSource.direct(Data(reply.utf8))) != nil)
        precondition((try? AudioSource.direct(Data(reply.replacingOccurrences(of: "OK", with: "LOGIN_REQUIRED").utf8))) == nil)
        precondition((try? AudioSource.direct(Data(reply.replacingOccurrences(of: ".com/", with: ".com.evil.test/").utf8))) == nil)
        precondition(AudioSource.video("yt:abcdefghijk") == "abcdefghijk" && AudioSource.video("sp:abcdefgh") == nil)
        func candidate(_ id: String, _ title: String, _ length: Double, artist: String = "Singer") -> Track {
            Track(id: id, title: title, artists: [.init(id: nil, name: artist)], durationMs: length,
                  album: nil, cover: nil, explicit: nil, audioVariant: nil, type: nil)
        }
        let imported = candidate("sp:abc", "A Song", 180000)
        let unrelated = [candidate("aaaaaaaaaaa", "A Song (Remix)", 180000),
                         candidate("bbbbbbbbbbb", "A Song - Live", 180000),
                         candidate("ccccccccccc", "A Song", 180000, artist: "Other"),
                         candidate("ddddddddddd", "A Song", 200000),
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
        StreamStub.routes = ["/v1/catalog/search": (200, String(decoding: results, as: UTF8.self)),
                             "/youtubei/v1/player": (200, reply), "/v1/stream/resolve": (502, "{}")]
        let matched = try await AudioSource.resolve(imported, source: .automatic, worker: api)
        let alternateSC = try await AudioSource.resolve(sc, source: .automatic, worker: api)
        precondition(matched.url.host == "r.googlevideo.com" && alternateSC.url == matched.url)
        StreamStub.routes["/youtubei/v1/player"] = (403, "{}")
        StreamStub.routes["/v1/stream/resolve"] = workerRoute
        let fallback = try await AudioSource.resolve(imported, source: .automatic, worker: api)
        precondition(fallback.url.host == Worker.host)
        print("PASS: Worker-only mode, Spotify matching, SoundCloud priority and HTTP 403 fallback")
        var urls = StreamCache()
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
