import AVFoundation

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
