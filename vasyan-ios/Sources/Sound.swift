import AVFoundation

struct Sound: Codable, Equatable {
    static let frequencies: [Float] = [32,64,125,250,500,1000,2000,4000,8000,16000]
    static let flat = Array(repeating: Float(0), count: frequencies.count)
    var bands = flat
    var enabled = false
    var shift: Float = 0
    var reverb: Float = 0
    var custom: [String: [Float]] = [:]
    var active: Bool { (enabled && bands != Self.flat) || shift != 0 || reverb > 0 }

    static func restore() -> Self {
        guard let data = UserDefaults.standard.data(forKey: "sound"),
              let s = try? JSONDecoder().decode(Self.self, from: data),
              s.bands.count == 10, s.custom.values.allSatisfy({ $0.count == 10 }) else { return Self() }
        return s
    }

    static let presets: [(String, [Float])] = [
        ("Hi-Fi", [2, 1.5, 0.5, 0, -0.5, 0, 0.5, 1.5, 2, 2.5]),
        ("Чёткость", [0, 0, -0.5, -1.5, -1, 0, 1.5, 2, 1.5, 1]),
        ("Тепло", [1.5, 2, 1.5, 0.5, 0, 0, -0.5, -1, -1, -1.5]),
        ("Простор", [1, 1, 0, -1, -1.5, -1, 0, 1, 2, 2.5]),
        ("Наушники", [2.5, 2, 1, 0, -0.5, 0, 1, 1.5, 0.5, -0.5]),
        ("Ноутбук", [-4, -1, 2, 2.5, 1, 0, 1, 1.5, 1, 0]),
        ("Ночь", [-2, -1.5, -0.5, 0, 0.5, 1, 1, 0, -1, -2]),
        ("Плотность", [1, 2, 1.5, 0, -1.5, -0.5, 1, 1.5, 0.5, 0]),
        ("Мягкость", [0.5, 0.5, 0.5, 0, 0, 0, -1, -2, -1, 0]),
        ("Поп", [-1, 0, 1.5, 2.5, 2, 0.5, -0.5, 0, 1, 1.5]),
        ("Рок", [3, 2.5, 1, -0.5, -1, -0.5, 1, 2, 2.5, 2.5]),
        ("Хип-хоп", [4, 3.5, 1.5, 0.5, -0.5, -0.5, 0.5, 0, 1, 1.5]),
        ("Электроника", [3.5, 3, 1, 0, -1.5, 0, 1, 1, 2.5, 3]),
        ("Джаз", [2, 1.5, 0.5, 1, -1, -1, 0, 1, 1.5, 2]),
        ("Классика", [2, 1.5, 1, 0.5, 0, 0, 0, 1, 1.5, 2]),
        ("Акустика", [1.5, 1, 1, 1.5, 0.5, 0.5, 1, 1.5, 1, 0.5]),
        ("R&B", [3, 3, 1.5, 0, -1, 0, 1, 1, 1.5, 2]),
        ("Lo-Fi", [1, 1.5, 2, 1, 0, -0.5, -1.5, -2.5, -4, -6]),
        ("Басы", [6, 5, 4, 2, 0, 0, 0, 0, 0, 0]),
        ("Глубокий бас", [9, 8, 5, 1, -1, 0, 0, 0, 0, 0]),
        ("Меньше баса", [-6, -5, -3, -1, 0, 0, 0, 0, 0, 0]),
        ("Вокал", [-2, -2, -1, 0, 2, 4, 4, 2, 0, -1]),
        ("Высокие", [0, 0, 0, 0, 0, 0, 2, 4, 5, 6]),
        ("Громкость", [5, 4, 2, 0, -1, 0, 0, 2, 4, 5]),
    ]
}

// The file clock counts source frames before the time/pitch unit.
@MainActor final class AudioGraph {
    let engine = AVAudioEngine()
    let node = AVAudioPlayerNode()
    private let trim = AVAudioUnitEQ(numberOfBands: 1)
    private let eq = AVAudioUnitEQ(numberOfBands: 10)
    func setGain(_ gain: Float) {
        node.volume = min(1, gain)
        trim.globalGain = gain > 1 ? min(6, 20 * log10(gain)) : 0
    }
    private let tempo = AVAudioUnitTimePitch()
    private let room = AVAudioUnitReverb()
    private let file: AVAudioFile
    private var offset = 0.0
    private var generation = UUID()
    var ended: (() -> Void)?
    var length: Double { Double(file.length) / file.processingFormat.sampleRate }
    var seconds: Double {
        guard let t = node.lastRenderTime, let p = node.playerTime(forNodeTime: t) else { return offset }
        return min(length, offset + max(0, Double(p.sampleTime) / p.sampleRate))
    }

    init(_ url: URL) throws {
        file = try AVAudioFile(forReading: url)
        let f = file.processingFormat
        guard (1...2).contains(f.channelCount), f.sampleRate >= 8000,
              file.length > 0, file.length <= Int64(UInt32.max) else { throw URLError(.cannotDecodeContentData) }
        trim.bands[0].bypass = true
        let chain: [AVAudioNode] = [node, trim, tempo, eq, room]
        chain.forEach(engine.attach)
        for (a,b) in zip(chain, Array(chain.dropFirst()) + [engine.mainMixerNode]) {
            engine.connect(a, to: b, format: f)
        }
        room.loadFactoryPreset(.largeHall)
        for (i,b) in eq.bands.enumerated() {
            b.filterType = .parametric
            b.frequency = min(Sound.frequencies[i], Float(f.sampleRate * 0.48))
            b.bandwidth = 1
        }
    }

    func configure(_ sound: Sound, speed: Float, preserve: Bool) {
        tempo.rate = speed
        tempo.pitch = min(2400, max(-2400, 100 * sound.shift + (preserve ? 0 : 1200 * log2(speed))))
        room.wetDryMix = sound.reverb
        room.bypass = sound.reverb == 0
        eq.bypass = !sound.enabled
        eq.globalGain = -max(0, sound.bands.max() ?? 0)
        for (i,b) in eq.bands.enumerated() {
            b.bypass = Double(Sound.frequencies[i]) >= file.processingFormat.sampleRate / 2
            b.gain = sound.bands[i]
        }
    }

    func seek(_ seconds: Double) {
        generation = UUID()
        let token = generation
        node.stop()
        let frame = min(file.length - 1, Int64(max(0, min(length, seconds)) * file.processingFormat.sampleRate))
        offset = Double(frame) / file.processingFormat.sampleRate
        node.scheduleSegment(file, startingFrame: frame, frameCount: UInt32(file.length - frame),
                             at: nil, completionCallbackType: .dataPlayedBack) { [weak self] _ in
            Task { @MainActor in
                guard let self, self.generation == token, self.engine.isRunning else { return }
                self.ended?()
            }
        }
    }
    func play() throws {
        if !engine.isRunning { try engine.start() }
        node.play()
    }
    func pause() { node.pause(); engine.pause() }
    func stop() { generation = UUID(); node.stop(); engine.stop() }
}

// Equal spacing for the ten octave bands. The centre line is unity gain.
enum BandScale {
    static let labels = ["32","64","125","250","500","1k","2k","4k","8k","16k"]
    static func index(_ x: CGFloat, width: CGFloat) -> Int {
        Int(min(9, max(0, x * 10 / max(width, 1))))
    }
    static func y(_ gain: Float, height: CGFloat) -> CGFloat {
        height * (12 - CGFloat(gain)) / 24
    }
    static func gain(_ y: CGFloat, height: CGFloat) -> Float {
        let value = Float(12 - 24 * y / max(1, height))
        return min(12, max(-12, (value * 2).rounded() / 2))
    }
    static func title(_ i: Int) -> String {
        let hz = Int(Sound.frequencies[i])
        return hz >= 1000 ? "\(hz / 1000) кГц" : "\(hz) Гц"
    }
    static func db(_ gain: Float) -> String {
        let magnitude = abs(gain).formatted(.number.precision(.fractionLength(0...1)))
        return (gain > 0 ? "+" : gain < 0 ? "−" : "") + magnitude + " дБ"
    }
}
