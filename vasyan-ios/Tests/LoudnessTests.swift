import AVFoundation

@main struct LoudnessTests {
    static func main() throws {
        let format = AVAudioFormat(standardFormatWithSampleRate: 48000, channels: 2)!
        let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".caf")
        defer { try? FileManager.default.removeItem(at: url) }
        let pcm = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 48000)!
        pcm.frameLength = 48000
        for i in 0..<48000 {
            let x = Float(0.5 * sin(.pi * Double(i) / 24))
            pcm.floatChannelData![0][i] = x
            pcm.floatChannelData![1][i] = x
        }
        do {
            let file = try AVAudioFile(forWriting: url, settings: AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 48000, channels: 2, interleaved: true)!.settings)
            for _ in 0..<40 { try file.write(from: pcm) }
        }
        let result = try Loudness.measure(url)!
        precondition(abs(result - 8) < 0.3)
        precondition(Loudness.gain(db: -16) == 1 && Loudness.gain(db: 18) < 0.13)
        precondition(abs(Loudness.gain(db: 6) - 0.5) < 0.01 && Loudness.gain(db: nil) == 0.9)
        let measured = try Loudness.analyze(url)!
        precondition((0.49...0.55).contains(measured.peak))
        precondition(abs(Loudness.Level(db: -12, peak: 0.1).gain - 1.995) < 0.001)
        precondition(Loudness.Level(db: -12, peak: 0.96).gain * 0.96 <= 0.892)
        print("PASS: stereo 1 kHz sample, gain and limits")
    }
}
