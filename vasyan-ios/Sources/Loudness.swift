import Foundation
import AVFoundation

import Accelerate
import CryptoKit

enum Loudness {
    static func gain(db: Double?) -> Double {
        guard let db, db.isFinite else { return 0.9 }
        return max(0.125, min(1, pow(10, -db / 20)))
    }

    private struct Filter {
        let b0, b1, b2, a1, a2: Double
        var z1 = 0.0, z2 = 0.0
        mutating func run(_ x: Double) -> Double {
            let y = b0 * x + z1
            z1 = b1*x - a1*y + z2
            z2 = b2*x - a2*y
            return y
        }
    }

    private struct Channel {
        var shelf, high: Filter
        init(_ rate: Double) {
            let k = tan(.pi * 1681.97445 / rate), q = 0.70717524
            let h = pow(10.0, 3.99984385 / 20), b = pow(h, 0.49966677)
            let d = 1 + k/q + k*k
            shelf = Filter(b0: (h+b*k/q+k*k)/d, b1: 2*(k*k-h)/d, b2: (h-b*k/q+k*k)/d,
                           a1: 2*(k*k-1)/d, a2: (1-k/q+k*k)/d)
            let j = tan(.pi * 38.13547 / rate), t = j/0.50032704, e = 1+t+j*j
            high = Filter(b0: 1, b1: -2, b2: 1, a1: 2*(j*j-1)/e, a2: (1-t+j*j)/e)
        }
        mutating func energy(_ x: Float) -> Double {
            let y = high.run(shelf.run(Double(x)))
            return y*y
        }
    }

    struct Level: Codable {
        let db: Double // integrated LUFS relative to -14
        let peak: Double
        var gain: Double {
            min(pow(10, -db / 20), pow(10, 6.0 / 20), pow(10, -1.0 / 20) / max(peak, 1e-8))
        }
    }

    // ITU-R BS.1770 Annex 2, four phases at 4x oversampling.
    private static let phases: [[Float]] = {
        let a: [Float] = [14,90,-161,272,-487,1125,7964,-838,390,-218,122,-68]
        let b: [Float] = [-239,240,-424,730,-1364,3810,6388,-1641,832,-477,271,-155]
        return [a, b, Array(a.reversed()), Array(b.reversed())].map { row in row.map { $0 / 8192 } }
    }()

    static func measure(_ url: URL) throws -> Double? { try analyze(url)?.db }

    static func analyze(_ url: URL) throws -> Level? {
        guard url.isFileURL, url.pathExtension != "movpkg" else { return nil }
        let info = try url.resourceValues(forKeys: [.fileSizeKey, .contentModificationDateKey])
        let identity = "bs1770-v1/\(url.path)/\(info.fileSize ?? 0)/\(info.contentModificationDate?.timeIntervalSince1970 ?? 0)"
        let key = SHA256.hash(data: Data(identity.utf8)).map { String(format: "%02x", $0) }.joined()
        let folder = URL.cachesDirectory.appendingPathComponent("TrackLevels")
        let path = folder.appendingPathComponent(key)
        if let data = try? Data(contentsOf: path), let level = try? JSONDecoder().decode(Level.self, from: data),
           level.peak > 0 { return level }
        let file = try AVAudioFile(forReading: url)
        let rate = file.processingFormat.sampleRate, n = Int(file.processingFormat.channelCount)
        guard (8000...192000).contains(rate), (1...2).contains(n) else { return nil }
        let hop = Int((rate / 10).rounded())
        guard let pcm = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: UInt32(hop)) else { return nil }
        var channels = Array(repeating: Channel(rate), count: n)
        var tails = Array(repeating: [Float](repeating: 0, count: 11), count: n)
        var input = [Float](repeating: 0, count: hop + 11)
        var output = [Float](repeating: 0, count: hop)
        var peak: Float = 0
        var parts = [Double](), energy = [Double]()
        while true {
            try Task.checkCancellation()
            let remaining = file.length - file.framePosition
            if remaining > 0 {
                try file.read(into: pcm, frameCount: UInt32(min(remaining, Int64(hop))))
            } else { pcm.frameLength = 0 }
            let frames = Int(pcm.frameLength)
            guard let samples = pcm.floatChannelData else { return nil }
            let count = frames == 0 ? 11 : frames
            var total = 0.0
            for i in 0..<n {
                for j in 0..<11 { input[j] = tails[i][j] }
                var channel = channels[i]
                for f in 0..<count {
                    let x: Float = frames == 0 ? 0 : samples[i][f]
                    input[11+f] = x
                    peak = max(peak, abs(x))
                    total += channel.energy(x)
                }
                channels[i] = channel
                for j in 0..<11 { tails[i][j] = input[count+j] }
                for phase in phases {
                    vDSP_conv(input, 1, phase, 1, &output, 1, vDSP_Length(count), 12)
                    var high: Float = 0
                    vDSP_maxmgv(output, 1, &high, vDSP_Length(count))
                    peak = max(peak, high)
                }
            }
            if frames == 0 { break }
            if frames == hop {
                parts.append(total / Double(hop))
                if parts.count >= 4 { energy.append(parts.suffix(4).reduce(0,+) / 4) }
            }
        }
        let audible = energy.filter { $0.isFinite && $0 > pow(10, (-70+0.691)/10) }
        guard !audible.isEmpty, peak.isFinite, peak > 0 else { return nil }
        let gate = audible.reduce(0,+) / Double(audible.count) / 10
        let final = audible.filter { $0 >= gate }
        let db = max(-24, min(18, 14 - 0.691 + 10*log10(final.reduce(0,+) / Double(final.count))))
        let result = Level(db: db, peak: Double(peak))
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try? JSONEncoder().encode(result).write(to: path, options: .atomic)
        return result
    }

    static func background(_ url: URL) async -> Level? {
        let work = Task.detached(priority: .utility) { try? analyze(url) }
        return await withTaskCancellationHandler(operation: { await work.value }, onCancel: { work.cancel() })
    }
}
