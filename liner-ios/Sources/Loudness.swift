import Foundation
import AVFoundation

// Same K-weighting and target as the Android client. Never boost quiet recordings.
enum Loudness {
    static func gain(db: Double?) -> Double {
        guard let db, db.isFinite else { return 0.9 }
        return max(0.25, min(1, pow(10, -db / 20)))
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
            high = Filter(b0: 1/e, b1: -2/e, b2: 1/e, a1: 2*(j*j-1)/e, a2: (1-t+j*j)/e)
        }
        mutating func energy(_ x: Float) -> Double {
            let y = high.run(shelf.run(Double(x)))
            return y*y
        }
    }

    // Estimate on three excerpts of up to 12s. Avoid a full decode of long recordings.
    static func measure(_ url: URL) throws -> Double? {
        guard url.isFileURL, url.pathExtension != "movpkg" else { return nil }
        let file = try AVAudioFile(forReading: url)
        let rate = file.processingFormat.sampleRate, n = Int(file.processingFormat.channelCount)
        guard (8000...192000).contains(rate), (1...2).contains(n) else { return nil }
        let hop = Int(rate / 10)
        guard let pcm = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: UInt32(hop)) else { return nil }
        let size = Int64(120 * hop)
        let starts: [Int64] = file.length > size*3
            ? [file.length/5 - size/2, file.length/2 - size/2, file.length*4/5 - size/2] : [0]
        var energy: [Double] = []
        for start in starts {
            file.framePosition = start
            var channels = Array(repeating: Channel(rate), count: n)
            var parts: [Double] = []
            for _ in 0..<(starts.count == 1 ? 360 : 120) {
                try Task.checkCancellation()
                try file.read(into: pcm, frameCount: UInt32(hop))
                guard Int(pcm.frameLength) == hop, let samples = pcm.floatChannelData else { break }
                var total = 0.0
                for i in 0..<n {
                    var channel = channels[i]
                    for f in 0..<hop { total += channel.energy(samples[i][f]) }
                    channels[i] = channel
                }
                parts.append(total / Double(hop))
                if parts.count >= 4 { energy.append(parts.suffix(4).reduce(0,+) / 4) }
            }
        }
        let audible = energy.filter { $0.isFinite && $0 > pow(10, (-70+0.691)/10) }
        guard !audible.isEmpty else { return nil }
        let gate = audible.reduce(0,+) / Double(audible.count) / 10
        let final = audible.filter { $0 >= gate }
        return max(-24, min(18, 14 - 0.691 + 10*log10(final.reduce(0,+) / Double(final.count))))
    }
}
