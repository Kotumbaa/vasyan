import AVFoundation
import MediaPlayer
import Combine
import UIKit
import Network

@MainActor final class PlaybackTime: ObservableObject {
    @Published var seconds = 0.0
}

@MainActor final class Player: ObservableObject {
    @Published private(set) var track: Track?
    @Published private(set) var playing = false
    @Published private(set) var loading = false
    // Keep frequent time updates out of the rest of the interface.
    let time = PlaybackTime()
    private var position: Double {
        get { time.seconds }
        set { time.seconds = newValue }
    }
    @Published private(set) var duration = 0.0
    @Published private(set) var error: String?
    @Published private(set) var playlist = PlaybackQueue()
    @Published private(set) var sleepEnd: Date?
    @Published private(set) var mood: Mood?
    @Published private(set) var rate: Float = UserDefaults.standard.object(forKey: "rate") as? Float ?? 1
    @Published private(set) var radio = false
    @Published var similar = UserDefaults.standard.bool(forKey: "similar") {
        didSet { UserDefaults.standard.set(similar, forKey: "similar"); publish() }
    }
    private var continuation: Bool {
        mood != nil || radio || (similar && track?.local == false && playlist.repeatMode == .off
                                 && network.currentPath.status == .satisfied)
    }
    func station(_ song: Track) {
        guard !song.local else { return }
        start([song])
        playlist.repeatMode = .off
        radio = true
        more(); publish()
    }
    @Published var waveProblem: String?
    weak var account: Account?
    var queue: [Track] { playlist.tracks }
    var index: Int { playlist.index }
    @Published private(set) var recent: [Track] = []
    private var listened = 0.0
    private var backward = false
    private let listeningSession = UUID().uuidString
    private var owner: UUID?
    private var refill: Task<Void, Never>?
    private var awaitingMore = false
    private var artwork: MPMediaItemArtwork?
    private var coverRequest: Task<Void, Never>?
    private var initialSeek = 0.0
    var readyForHandoff: Bool { playing && !loading && initialSeek == 0 && error == nil }
    private var observers = Set<AnyCancellable>()
    private var interrupted = false
    private let snapshot = URL.applicationSupportDirectory.appendingPathComponent("queue.json")
    private var queueOwner: String?
    struct Snapshot: Codable { var queue: PlaybackQueue; var time: Double; var uid: String? }

    @Published var normalized = UserDefaults.standard.object(forKey: "normalize") as? Bool ?? true {
        didSet { UserDefaults.standard.set(normalized, forKey: "normalize"); adjustGain(); configureSound() }
    }
    @Published var preservePitch = UserDefaults.standard.object(forKey: "pitch") as? Bool ?? true {
        didSet {
            UserDefaults.standard.set(preservePitch, forKey: "pitch")
            configureSound()
            player.currentItem?.audioTimePitchAlgorithm = preservePitch ? .spectral : .varispeed
        }
    }
    @Published var prefetch = UserDefaults.standard.object(forKey: "prefetch") as? Bool ?? true {
        didSet { UserDefaults.standard.set(prefetch, forKey: "prefetch"); prepareNext() }
    }
    private var saveSound: Task<Void,Never>?
    @Published var sound = Sound.restore() {
        didSet {
            saveSound?.cancel()
            saveSound = Task {
                try? await Task.sleep(for: .milliseconds(180))
                if !Task.isCancelled { storeSound() }
            }
            configureSound()
        }
    }
    @Published private(set) var effectStatus: String?
    @Published var source = AudioSource.preference {
        didSet {
            UserDefaults.standard.set(source.rawValue, forKey: "source")
            cancelMix(); ahead?.cancel(); streams = StreamCache(); nextSong = nil; prepareSecond(nil); secondFile = nil
            prepareNext()
        }
    }
    @Published var cacheMB = UserDefaults.standard.integer(forKey: "audioMB") {
        didSet {
            UserDefaults.standard.set(cacheMB, forKey: "audioMB")
            if cacheMB > 0 { trimCache(cacheMB); configureSound() }
        }
    }
    @Published private(set) var cacheVersion = 0
    private var cacheEpoch = UUID()
    func trimCache(_ mb: Int) {
        if mb == 0 { cacheEpoch = UUID(); cancelMix(); prepared = nil; prepareSecond(nil); secondFile = nil }
        do { try AudioCache.shared.trim(mb * 1048576); cacheVersion += 1 }
        catch { Offline.shared.message = error.localizedDescription }
    }
    private var graph: AudioGraph?
    private var graphClock: AnyCancellable?
    private var preparation: Task<Void, Never>?
    private var temporary: URL?
    private var streamURL: URL?
    @Published private(set) var routeName = ""
    @Published private(set) var eventsLog: [String] = []
    private func note(_ event: String) {
        eventsLog = [Date().formatted(date: .omitted, time: .standard) + "  " + event] + eventsLog.prefix(29)
    }
    private var currentSource = AudioSource.worker
    private var wantsPlayback = false
    private var failedRoute: AudioSource.Route?
    private var alternateFailed = false
    private var startup: StartupMeasurement?
    private func finishStartup(_ status: StartupMeasurement.Status) {
        guard let sample = startup else { return }
        startup = nil
        player.currentItem?.preferredForwardBufferDuration = 0
        StartupMeasurement.save(sample.report(status, at: ProcessInfo.processInfo.systemUptime))
    }

    private var startupWatch: Task<Void, Never>?
    private var failedInRow = 0
    @Published var skipUnavailable = UserDefaults.standard.bool(forKey: "skipUnavailable") {
        didSet { UserDefaults.standard.set(skipUnavailable, forKey: "skipUnavailable") }
    }
    private var reconnect = false
    private let network = NWPathMonitor()
    weak var lan: Connect?
    private var db: Double?
    private var measuredLevel: Loudness.Level?
    @Published private(set) var level = 1.0
    private var ahead: Task<Void, Never>?
    private var nextSong: Track?
    private var secondSong: Track?
    private var secondTask: Task<Void, Never>?
    private var secondFile: PreparedFile?
    private var triedCachedCopy = false
    @Published var crossfade = UserDefaults.standard.object(forKey: "crossfade") as? Bool ?? true {
        didSet {
            UserDefaults.standard.set(crossfade, forKey: "crossfade")
            cancelMix()
        }
    }
    private struct PreparedFile {
        let song: Track
        let url: URL
        let level: Loudness.Level?
        let db: Double?
    }
    private var prepared: PreparedFile?
    private var mixing: (audio: AudioGraph, file: PreparedFile)?
    private var ramp: Task<Void, Never>?
    private var mixFraction: Float = 0
    private var streams = StreamCache()
    private var player = AVPlayer()
    private var request: Task<Void, Never>?
    private var clock: Any?
    private var itemWatch: NSKeyValueObservation?
    private var rateWatch: NSKeyValueObservation?
    private var events = Set<AnyCancellable>()
    private var remoteTargets: [Any] = []

    var hasNext: Bool { playlist.next != nil || continuation }

    init() {
        network.pathUpdateHandler = { [weak self] path in
            Task { @MainActor in
                guard let self else { return }
                self.streams = StreamCache()
                self.cancelMix()
                self.ahead?.cancel()
                self.prepareSecond(nil)
                self.nextSong = nil
                guard path.status == .satisfied else { return }
                self.account?.flushHistory()
                self.prepareNext()
                guard self.reconnect else { return }
                self.reconnect = false
                self.resume()
            }
        }
        network.start(queue: DispatchQueue(label: "dev.vasyan.network"))
        NotificationCenter.default.publisher(for: AVAudioSession.routeChangeNotification)
            .receive(on: DispatchQueue.main).sink { [weak self] note in
                if note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt ==
                    AVAudioSession.RouteChangeReason.oldDeviceUnavailable.rawValue { self?.pause() }
            }.store(in: &observers)
        NotificationCenter.default.publisher(for: .AVAudioEngineConfigurationChange)
            .receive(on: DispatchQueue.main).sink { [weak self] note in
                guard let self, let graph = self.graph, note.object as? AVAudioEngine === graph.engine else { return }
                let restart = self.playing
                graph.seek(self.position)
                if restart { self.resume() }
            }.store(in: &observers)
        observePlayer()
        let center = MPRemoteCommandCenter.shared()
        bind(center.likeCommand) { p in
            guard let account = p.account, account.uid != nil, let song = p.lan?.remoteSong ?? p.track,
                  !song.local, !account.contains(song) else { return }
            Task { await account.toggle(song) }
        }
        bind(center.playCommand) { if !$0.route("play") { $0.resume() } }
        bind(center.pauseCommand) { if !$0.route("pause") { $0.pause() } }
        bind(center.togglePlayPauseCommand) { if !$0.route("toggle") { $0.toggle() } }
        bind(center.previousTrackCommand) { if !$0.route("prev") { $0.previous() } }
        bind(center.nextTrackCommand) { if !$0.route("next") { $0.next() } }
        remoteTargets.append(center.changePlaybackPositionCommand.addTarget { [weak self] event in
            guard let event = event as? MPChangePlaybackPositionCommandEvent else { return .commandFailed }
            let position = event.positionTime
            Task { @MainActor in if let self, !self.route("seek", seconds: position) { self.seek(position) } }
            return .success
        })
    }

    private func observePlayer() {
        player.actionAtItemEnd = .pause
        clock = player.addPeriodicTimeObserver(forInterval: CMTime(seconds: 0.1, preferredTimescale: 600),
                                                queue: .main) { [weak self] _ in
            Task { @MainActor in self?.tick() }
        }
        rateWatch = player.observe(\.timeControlStatus, options: [.new]) { [weak self] _, _ in
            Task { @MainActor in self?.updateRate() }
        }
    }

    private func bind(_ command: MPRemoteCommand, _ action: @escaping @MainActor (Player) -> Void) {
        remoteTargets.append(command.addTarget { [weak self] _ in
            Task { @MainActor in if let self { action(self) } }
            return .success
        })
    }

    #if LOCAL_PLAYBACK_CHECK
    private var checkingLocal = false

    private func checkLocalPlayback(id: String, digest: String) async {
        let report = URL.cachesDirectory.appendingPathComponent("local-check.txt")
        func log(_ status: String) {
            let line = Date().ISO8601Format() + " " + status
            try? line.write(to: report, atomically: true, encoding: .utf8)
        }
        guard let song = track, song.id == id, playlist.current == song, !playing, !loading
        else { log("Selection changed"); return }
        if Offline.shared.url(song) == nil {
            do { try await Offline.shared.acceptLocalRecording(song, digest: digest) }
            catch { log("Import failed \((error as NSError).code)"); return }
        }
        guard track == song, !playing, !loading, let url = Offline.shared.url(song)
        else { log("Local file unavailable or selection changed"); return }
        let start = position
        checkingLocal = true
        defer {
            if track == song {
                pause()
                seek(start)
                listened = 0
                backward = false
            }
            checkingLocal = false
            adjustGain()
        }
        load(index)
        for _ in 0..<50 {
            try? await Task.sleep(for: .milliseconds(200))
            guard track == song, error == nil, !Task.isCancelled else { log("Playback interrupted"); return }
            if playing, streamURL == url, position >= 2 {
                log("playing=true local=true position=\(position) duration=\(duration) engine=\(graph == nil ? "AVPlayer" : "AVAudioEngine")")
                return
            }
        }
        log("Timeout position=\(position)")
    }
    #endif

    func attach(_ account: Account) {
        if self.account == nil {
            self.account = account
            queueOwner = account.uid
            if !UserDefaults.standard.bool(forKey: "emptyStart"), let data = try? Data(contentsOf: snapshot),
               let saved = try? JSONDecoder().decode(Snapshot.self, from: data),
               saved.uid == account.uid, let song = saved.queue.current {
                playlist = saved.queue; track = song; recent = [song]
                duration = max(0, (song.durationMs ?? 0)/1000)
                position = saved.time
            }
            #if LOCAL_PLAYBACK_CHECK
            let env = ProcessInfo.processInfo.environment
            if let id = env["VASYAN_VERIFY_LOCAL_ID"], let digest = env["VASYAN_LOCAL_SHA256"] {
                Task { await self.checkLocalPlayback(id: id, digest: digest) }
            }
            #endif
            NotificationCenter.default.publisher(for: AVAudioSession.interruptionNotification)
                .receive(on: DispatchQueue.main).sink { [weak self] note in
                    guard let self, let info = note.userInfo,
                          let kind = info[AVAudioSessionInterruptionTypeKey] as? UInt else { return }
                    if kind == AVAudioSession.InterruptionType.began.rawValue {
                        let active = self.playing || self.loading
                        self.pause()
                        self.interrupted = active
                    } else if self.interrupted {
                        self.interrupted = false
                        let options = info[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0
                        if AVAudioSession.InterruptionOptions(rawValue: options).contains(.shouldResume) {
                            self.resume()
                        }
                    }
                }.store(in: &observers)
        } else if queueOwner != account.uid {
            pause(); resetAudio(); stopWave(); coverRequest?.cancel()
            ahead?.cancel(); nextSong = nil; streams = StreamCache(); prepareSecond(nil); secondFile = nil
            events.removeAll(); itemWatch = nil; player.replaceCurrentItem(with: nil)
            track = nil; recent = []; playlist = PlaybackQueue(); owner = nil; listened = 0
            MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
            eventsLog = []; queueOwner = account.uid
            try? FileManager.default.removeItem(at: Self.failureFile)
            try? FileManager.default.removeItem(at: snapshot)
        }
    }

    private func storeSound() {
        UserDefaults.standard.set(try? JSONEncoder().encode(sound), forKey: "sound")
    }
    func save() {
        storeSound()
        guard playlist.current != nil else { return }
        let state = Snapshot(queue: playlist, time: position, uid: queueOwner)
        try? JSONEncoder().encode(state).write(to: snapshot, options: .atomic)
    }

    private func stopWave() {
        refill?.cancel(); refill = nil; mood = nil; radio = false; waveProblem = nil; awaitingMore = false
    }

    func start(_ tracks: [Track], at i: Int = 0, wave: Mood? = nil, seconds: Double = 0) {
        guard tracks.indices.contains(i) else { return }
        failedInRow = 0
        record(false)
        stopWave()
        playlist.start(tracks, at: i)
        if wave != nil { playlist.repeatMode = .off }
        mood = wave
        load(i, seconds: seconds)
    }

    func jump(_ i: Int) { if queue.indices.contains(i) { load(i) } }
    func enqueue(_ song: Track, next: Bool) {
        if queue.isEmpty { start([song]); return }
        playlist.add(song, next: next); publish()
    }
    func remove(_ i: Int) { playlist.remove(i); publish(); more() }
    func move(_ i: Int, to j: Int) { playlist.move(i, to: j); publish(); more() }
    func shuffle() { playlist.shuffle(); publish(); more() }
    func cycle() {
        if radio || mood != nil { playlist.repeatMode = playlist.repeatMode == .one ? .off : .one; publish(); return }
        playlist.repeatMode = RepeatMode(rawValue: (playlist.repeatMode.rawValue + 1) % 3) ?? .off
        publish()
    }
    func volume(_ value: Double) { level = min(1, max(0, value)); adjustGain() }

    private struct Transition {
        let song: Track
        let stream: Worker.Stream
        let item: AVPlayerItem
        let standby: AVPlayer
        let level: Loudness.Level?
    }
    private var transition: Transition?

    private func discardTransition() {
        guard let old = transition else { return }
        transition = nil
        old.standby.pause()
        old.standby.replaceCurrentItem(with: nil)
        if mixing == nil {
            ramp?.cancel(); ramp = nil
            mixFraction = 0
            adjustGain()
        }
    }

    private func prepareTransition() {
        guard playing, wantsPlayback, prefetch, let next = nextSong,
              let i = playlist.next, queue[i] == next, playlist.repeatMode != .one,
              let length = graph?.length ?? player.currentItem?.duration.seconds,
              length.isFinite, length > 0 else { return }
        let remaining = length - position
        guard remaining > 0, remaining <= 15 else { return }
        guard crossfade, rate == 1, sleepEnd == nil, length >= 10,
              prepared == nil || transition != nil else { return }
        if transition == nil {
            guard mixing == nil, let stream = streams.lookup(next.id) else { return }
            let item = AVPlayerItem(url: stream.url)
            item.audioTimePitchAlgorithm = preservePitch ? .spectral : .varispeed
            item.preferredForwardBufferDuration = 5
            let standby = AVPlayer(playerItem: item)
            standby.volume = 0
            standby.automaticallyWaitsToMinimizeStalling = false
            transition = Transition(song: next, stream: stream, item: item, standby: standby, level: prepared?.level)
        }
        guard let t = transition, ramp == nil,
              remaining <= 1.6, remaining >= 0.25, t.item.status == .readyToPlay else { return }
        let incoming = t.standby
        incoming.playImmediately(atRate: 1)
        ramp = Task { [weak self] in
            while !Task.isCancelled {
                guard let self, self.transition?.item === t.item else { return }
                if t.item.status == .failed { self.discardTransition(); return }
                // A buffering stream must never mute the outgoing track.
                let elapsed = incoming.currentTime().seconds
                let active = incoming.timeControlStatus == .playing && elapsed.isFinite
                let target = active ? Float(min(1, max(0, elapsed / remaining))) : 0
                // Recover the outgoing gain smoothly when the incoming buffer stalls.
                self.mixFraction += min(0.10, max(-0.15, target - self.mixFraction))
                self.adjustGain()
                try? await Task.sleep(for: .milliseconds(20))
            }
        }
    }

    private func adoptTransition() -> Bool {
        guard let t = transition, let i = playlist.next, queue[i] == t.song,
              playlist.repeatMode != .one, t.item.status != .failed else { return false }
        let incoming = t.standby
        guard incoming.currentItem === t.item else { return false }
        transition = nil
        itemWatch = nil; events.removeAll()
        ramp?.cancel(); ramp = nil; mixFraction = 0
        if incoming !== player {
            if let clock { player.removeTimeObserver(clock) }
            rateWatch = nil
            player.pause(); player.replaceCurrentItem(with: nil)
            player = incoming
            observePlayer()
        }
        player.actionAtItemEnd = .pause
        player.automaticallyWaitsToMinimizeStalling = true
        t.item.preferredForwardBufferDuration = 0
        resetAudio()
        playlist.index = i
        owner = account?.epoch
        track = t.song
        currentSource = source
        failedRoute = nil
        alternateFailed = t.stream.alternateFailed
        streamURL = t.stream.url
        triedCachedCopy = t.stream.url.isFileURL && Offline.shared.url(t.song) != t.stream.url
        measuredLevel = t.level
        db = t.level?.db ?? t.stream.loudnessDb
        routeName = t.stream.url.isFileURL ? "На iPhone" : "Поток"
        let length = t.item.duration.seconds
        duration = length.isFinite ? length : (t.song.durationMs ?? 0) / 1000
        let elapsed = player.currentTime().seconds
        position = elapsed.isFinite ? max(0, elapsed) : 0
        listened = position
        error = nil; initialSeek = 0; wantsPlayback = true
        adjustGain()
        watch(t.item)
        updateCover(t.song)
        player.defaultRate = rate
        if player.rate == 0 { player.play() }
        watchStartup()
        updateRate()
        more()
        configureSound()
        return true
    }

    private func adjustGain() {
        #if LOCAL_PLAYBACK_CHECK
        if checkingLocal { player.volume = 0; graph?.setGain(0); return }
        #endif
        let correction = measuredLevel?.gain ?? Loudness.gain(db: db)
        let gain = Float(level * (normalized ? correction : 1))
        player.volume = min(1, gain) * (1 - mixFraction)
        graph?.setGain(gain * (1 - mixFraction))
        if let t = transition {
            let incoming = t.standby
            let correction = t.level?.gain ?? Loudness.gain(db: t.stream.loudnessDb)
            incoming.volume = min(1, Float(level * (normalized ? correction : 1))) * mixFraction
        }
        if let (audio, file) = mixing {
            let nextGain = file.level?.gain ?? Loudness.gain(db: file.db)
            audio.setGain(Float(level * (normalized ? nextGain : 1)) * mixFraction)
        }
    }

    private func cancelMix() {
        discardTransition()
        ramp?.cancel(); ramp = nil
        guard let mix = mixing else { return }
        mixing = nil
        mix.audio.stop()
        mixFraction = 0
        adjustGain()
    }

    private func mixIfReady() {
        guard crossfade, prefetch, mixing == nil, playing, wantsPlayback, rate == 1,
              sleepEnd == nil, playlist.repeatMode != .one, duration >= 10,
              let file = prepared, file.song == nextSong, file.song.id != track?.id,
              let next = playlist.next, queue[next] == file.song else { return }
        let length = graph?.length ?? player.currentItem?.duration.seconds ?? 0
        let remaining = length - position
        guard remaining.isFinite, (0.4...1.6).contains(remaining) else { return }
        prepared = nil
        do {
            let audio = try AudioGraph(file.url)
            guard audio.length > 4 else { return }
            audio.configure(sound, speed: rate, preserve: preservePitch)
            audio.setGain(0)
            audio.seek(0)
            try audio.play()
            mixing = (audio, file)
            let start = ProcessInfo.processInfo.systemUptime
            ramp = Task { [weak self] in
                while !Task.isCancelled {
                    guard let self, self.mixing?.audio === audio else { return }
                    let elapsed = ProcessInfo.processInfo.systemUptime - start
                    self.mixFraction = Float(min(1, elapsed / remaining))
                    self.adjustGain()
                    if self.mixFraction >= 1 { self.finished(); return }
                    try? await Task.sleep(for: .milliseconds(20))
                }
            }
        } catch { cancelMix() }
    }

    // Keep the incoming node running at its actual sample position.
    private func promoteMix() -> Bool {
        guard let (audio, file) = mixing, audio.node.isPlaying, let next = playlist.next,
              playlist.repeatMode != .one, queue[next] == file.song else {
            cancelMix()
            return false
        }
        mixing = nil
        mixFraction = 0
        ramp?.cancel(); ramp = nil
        itemWatch = nil; events.removeAll()
        player.pause(); player.replaceCurrentItem(with: nil)
        resetAudio()
        currentSource = source
        triedCachedCopy = Offline.shared.url(file.song) != file.url
        failedRoute = nil; alternateFailed = false
        owner = account?.epoch
        playlist.index = next
        track = file.song
        graph = audio
        streamURL = file.url
        measuredLevel = file.level
        db = file.level?.db ?? file.db
        routeName = "На iPhone"
        duration = audio.length
        position = audio.seconds
        listened = position
        initialSeek = 0
        error = nil
        audio.ended = { [weak self] in self?.finished() }
        adjustGain()
        updateCover(file.song)
        more()
        resume()
        return true
    }

    private func stageFile(_ song: Track, url: URL, db: Double?) async {
        let level = normalized ? await Loudness.background(url) : nil
        guard !Task.isCancelled, nextSong == song else { return }
        prepared = PreparedFile(song: song, url: url, level: level, db: db)
    }

    private func localStream(_ song: Track, source: AudioSource) -> Worker.Stream? {
        if let file = Offline.shared.url(song) {
            return .init(url: file, loudnessDb: Offline.shared.loudness(song))
        }
        if song.local { return nil }
        if let cached = AudioCache.shared.lookup(song, owner: queueOwner, source: source) { return cached }
        return source == .automatic ? Offline.shared.savedAlternative(for: song) : nil
    }

    private func upcomingStream(_ song: Track) async throws -> Worker.Stream? {
        guard prefetch, !song.local, song.id != track?.id else { return nil }
        if let hit = streams.lookup(song.id) { return hit }
        let path = network.currentPath
        guard path.status == .satisfied, !path.isConstrained,
              !ProcessInfo.processInfo.isLowPowerModeEnabled else { return nil }
        let choice = source
        let owner = queueOwner
        let stream = try await AudioSource.resolve(song, source: choice,
                                                   preferRelay: streams.preferRelayUntil > Date(),
                                                   collection: Bandcamp.saved(owner: owner))
        try Task.checkCancellation()
        guard prefetch, owner == queueOwner, choice == source, song.id != track?.id else { return nil }
        streams.store(stream, for: song.id)
        return stream
    }

    private func prepareSecond(_ song: Track?) {
        guard secondSong != song else { return }
        secondTask?.cancel()
        secondSong = song
        secondFile = nil
        guard let song else { return }
        secondTask = Task {
            do {
                try await Task.sleep(for: .milliseconds(750))
                guard secondSong == song, playlist.secondUpcoming == song, prefetch,
                      !ProcessInfo.processInfo.isLowPowerModeEnabled else { return }
                guard let stream = localStream(song, source: source) else {
                    // Only prepare a short-lived URL for the second slot.
                    guard !network.currentPath.isExpensive else { return }
                    _ = try await upcomingStream(song)
                    return
                }
                let url = stream.url
                let db = stream.loudnessDb
                guard url.isFileURL, try await AVURLAsset(url: url).load(.isPlayable) else { return }
                try Task.checkCancellation()
                let level = normalized ? await Loudness.background(url) : nil
                try Task.checkCancellation()
                guard secondSong == song else { return }
                secondFile = PreparedFile(song: song, url: url, level: level, db: db)
            } catch { /* Recheck the file on demand. */ }
        }
    }

    private func prepareNext() {
        #if LOCAL_PLAYBACK_CHECK
        if checkingLocal { return }
        #endif
        let candidate = playlist.next.map { queue[$0] }
        // AVPlayer can report a paused rate just before its end notification.
        let next = prefetch && (playing || mixing != nil || (transition != nil && wantsPlayback)) && playlist.repeatMode != .one ? candidate : nil
        let ready = secondFile
        prepareSecond(next == nil ? nil : playlist.secondUpcoming)
        guard next != nextSong else { return }
        ahead?.cancel()
        cancelMix(); prepared = nil
        nextSong = next
        guard let next else { return }
        if let ready, ready.song == next, FileManager.default.fileExists(atPath: ready.url.path),
           localStream(next, source: source)?.url == ready.url {
            prepared = ready
            return
        }
        ahead = Task {
            do {
                try await Task.sleep(for: .milliseconds(180))
                if let cached = localStream(next, source: source) {
                    await stageFile(next, url: cached.url, db: cached.loudnessDb)
                    return
                }
                guard let stream = try await upcomingStream(next) else { return }
                try Task.checkCancellation()
                let path = network.currentPath
                guard cacheMB > 0, prefetch, !path.isExpensive, !path.isConstrained,
                      !ProcessInfo.processInfo.isLowPowerModeEnabled, stream.url.host != Bandcamp.host else { return }
                let epoch = cacheEpoch
                let owner = queueOwner
                let choice = source
                let file = try await MediaFile.fetch(stream.url)
                defer { try? FileManager.default.removeItem(at: file) }
                try Task.checkCancellation()
                guard cacheEpoch == epoch, cacheMB > 0, queueOwner == owner, source == choice,
                      nextSong == next, track?.id != next.id else { return }
                let record = AudioCache.Record(song: next, db: stream.loudnessDb, source: choice.rawValue,
                                               owner: owner, ext: file.pathExtension)
                try AudioCache.shared.save(file, record: record, limit: cacheMB * 1048576)
                cacheVersion += 1
                if let cached = AudioCache.shared.lookup(next, owner: owner, source: choice) {
                    await stageFile(next, url: cached.url, db: cached.loudnessDb)
                }
            } catch { /* Normal playback retries on demand. */ }
        }
    }
    func speed(_ value: Float) {
        cancelMix()
        rate = min(2, max(0.5, value))
        UserDefaults.standard.set(rate, forKey: "rate")
        configureSound()
        if playing && graph == nil { player.rate = rate }
        publish()
    }
    func sleep(minutes: Int) {
        cancelMix()
        sleepEnd = minutes > 0 ? Date().addingTimeInterval(Double(minutes) * 60) : nil
    }
    func more() {
        guard continuation, let account, queue.count - index <= 4, refill == nil,
              radio || mood != nil || awaitingMore else { return }
        let mood = self.mood
        let seed = queue.last(where: { !$0.local })
        let ids = playlist.waveExclusions
        waveProblem = nil
        refill = Task {
            do {
                let songs: [Track]
                if let mood {
                    songs = try await account.wave(mood, excluding: ids)
                } else if let seed {
                    songs = try await Worker.live.related(seed, excluding: ids)
                } else { songs = [] }
                try Task.checkCancellation()
                guard playlist.appendUnique(songs) else { throw ServiceError(message: "Пока нет новых треков.") }
                while queue.count > 300 && index > 150 { playlist.remove(0) }
                refill = nil
                publish()
                if awaitingMore { awaitingMore = false; next() }
            } catch {
                guard !Task.isCancelled else { return }
                refill = nil
                waveProblem = error.localizedDescription
            }
        }
    }
    func next() {
        if index + 1 < queue.count { load(index + 1) }
        else if continuation { awaitingMore = true; more() }
        else if let next = playlist.next { load(next) }
    }

    private func record(_ ended: Bool, loop: Bool = false) {
        defer { listened = 0; backward = false }
        guard let account, let song = track, !song.local, listened >= 1, owner == account.epoch,
              let uid = account.uid, ListeningPolicy.enabled(uid) else { return }
        let ratio = min(1, listened / max(1, duration))
        let event = Listen(listeningSessionId: listeningSession, trackId: song.id, trackSnapshot: song,
                           playedDurationMs: Int(listened * 1000), trackDurationMs: Int(min(864000, duration) * 1000),
                           completionRate: ratio, completed: ended && ratio >= 0.8,
                           skipped: !ended && ratio < 0.3, hasSeekBackward: backward, loopCount: loop ? 1 : 0,
                           context: .init(type: radio ? "radio" : mood == nil ? "ios" : "wave"))
        account.enqueueHistory(event)
    }

    func previous() {
        if index > 0 && position < 4 { load(index - 1) }
        else if index == 0 && position < 4 && playlist.repeatMode == .all && !queue.isEmpty { load(queue.count - 1) }
        else if graph != nil || player.currentItem != nil { seek(0) }
        else if track != nil { load(index) }
    }

    func toggle() { if playing || loading { pause() } else { resume() } }

    func pause() {
        finishStartup(.cancelled)
        cancelMix()
        interrupted = false; awaitingMore = false; reconnect = false
        wantsPlayback = false
        graph?.pause(); graphClock = nil
        startupWatch?.cancel(); startupWatch = nil
        request?.cancel()
        request = nil
        player.pause()
        loading = false
        updateRate()
    }

    func resume() {
        guard track != nil, request == nil else { return }
        wantsPlayback = true
        lan?.claimPhone()
        if let end = sleepEnd, end <= Date() { sleepEnd = nil }
        if error != nil || (graph == nil && player.currentItem == nil) { load(index, seconds: position); return }
        if duration > 0 && position >= duration - 0.1 { seek(0) }
        do {
            #if os(iOS)
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.playback, mode: .default)
            try session.setActive(true)
            #endif
            if let graph {
                try graph.play()
                graphClock = Timer.publish(every: 0.1, on: .main, in: .common).autoconnect()
                    .sink { [weak self] _ in self?.tick() }
                updateRate()
                return
            }
            player.defaultRate = rate
            watchStartup()
            player.play()
        } catch { fail(error.localizedDescription) }
    }

    func seek(_ seconds: Double) {
        cancelMix()
        guard seconds.isFinite, duration > 0 else { return }
        backward = backward || seconds < position
        position = min(max(0, seconds), duration)
        if graph == nil && player.currentItem?.status != .readyToPlay {
            initialSeek = position
            publish()
            return
        }
        if let graph {
            let restart = wantsPlayback
            graph.seek(position)
            if restart { do { try graph.play() } catch { fail(error.localizedDescription) } }
            publish()
            return
        }
        player.seek(to: CMTime(seconds: position, preferredTimescale: 600),
                    toleranceBefore: .zero, toleranceAfter: .zero)
        publish()
    }

    private func updateCover(_ song: Track) {
        coverRequest?.cancel()
        artwork = nil
        coverRequest = Task {
            guard let image = await Pictures.shared.load(song, large: true), !Task.isCancelled else { return }
            artwork = MPMediaItemArtwork(boundsSize: image.size) { _ in image }
            publish()
        }
    }

    private func load(_ i: Int, seconds: Double = 0, fallback: Bool = false, lastResort: Bool = false) {
        let began = ProcessInfo.processInfo.systemUptime
        let isNext = track != nil && playlist.next == i
        if !fallback { lan?.resetTransfer() }
        if !fallback { record(false) }
        if !fallback { failedRoute = nil }
        alternateFailed = false
        owner = account?.epoch
        if !fallback { triedCachedCopy = false }
        let staged = prepared?.song == queue[i] ? prepared : secondFile
        let upcoming = secondFile
        var attempt = fallback ? startup : StartupMeasurement(started: began, next: isNext)
        if fallback {
            startup = nil
            attempt?.retry()
        }
        pause()
        startup = attempt
        resetAudio()
        // The current selection also owns cached files when its direct stream fails.
        if !fallback { currentSource = source }
        initialSeek = seconds.isFinite ? max(0, seconds) : 0
        updateCover(queue[i])
        itemWatch = nil
        events.removeAll()
        player.replaceCurrentItem(with: nil)
        let song = queue[i]
        playlist.index = i
        if let upcoming, let next = playlist.next, upcoming.song == queue[next] {
            secondFile = upcoming
        }
        track = song
        position = initialSeek
        duration = max(0, (song.durationMs ?? 0) / 1000)
        error = nil
        loading = true; wantsPlayback = true
        publish()
        more()
        watchStartup()
        request = Task {
            do {
                let stream: Worker.Stream
                if !fallback, let local = localStream(song, source: currentSource) {
                    stream = local
                    if Offline.shared.url(song) != local.url {
                        triedCachedCopy = true
                        note("Найдена сохранённая копия")
                    }
                }
                else if song.local { throw ServiceError(message: "Добавь файл заново через медиатеку.") }
                else if fallback, !triedCachedCopy, failedRoute == .local,
                        let cached = AudioCache.shared.lookup(song, owner: queueOwner, source: currentSource) {
                    triedCachedCopy = true
                    stream = cached
                }
                else if network.currentPath.status == .unsatisfied {
                    throw ServiceError(message: "Нет сети. Продолжим воспроизведение после подключения.")
                }
                else if lastResort {
                    stream = try await AudioSource.bandcampFallback(song, collection: Bandcamp.saved(owner: queueOwner),
                                                                    publicFailed: failedRoute == .bandcamp)
                    try Task.checkCancellation()
                    if currentSource == source { streams.store(stream, for: song.id) }
                }
                else if !fallback, currentSource == source, let hit = streams.lookup(song.id) {
                    stream = hit
                    startup?.path = .preparedURL
                } else {
                    stream = try await AudioSource.resolve(song, source: currentSource,
                                                           preferRelay: streams.preferRelayUntil > Date(),
                                                           excluding: failedRoute, collection: Bandcamp.saved(owner: queueOwner),
                                                           diagnostic: { [weak self] event in
                        guard !Task.isCancelled, self?.track?.id == song.id else { return }
                        self?.note(event)
                    })
                    try Task.checkCancellation()
                    if currentSource == source { streams.store(stream, for: song.id) }
                }
                try Task.checkCancellation()
                startup?.resolved = ProcessInfo.processInfo.systemUptime
                if stream.url.isFileURL { startup?.path = .local }
                else if startup?.path != .preparedURL { startup?.path = .network }
                if normalized && stream.url.isFileURL {
                    if let staged, staged.song == song, staged.url == stream.url, let level = staged.level {
                        measuredLevel = level
                    } else {
                        let analysis = await Loudness.background(stream.url)
                        try Task.checkCancellation()
                        measuredLevel = analysis
                    }
                }
                request = nil
                startupWatch?.cancel(); startupWatch = nil
                db = measuredLevel?.db ?? stream.loudnessDb
                adjustGain()
                let item = AVPlayerItem(url: stream.url)
                let path = network.currentPath
                item.preferredForwardBufferDuration = StartupMeasurement.bufferSeconds(
                    local: stream.url.isFileURL, constrained: path.isConstrained,
                    expensive: path.isExpensive, hls: stream.url.pathExtension.lowercased() == "m3u8")
                item.audioTimePitchAlgorithm = preservePitch ? .spectral : .varispeed
                player.replaceCurrentItem(with: item)
                watch(item)
                streamURL = stream.url
                alternateFailed = stream.alternateFailed
                switch AudioSource.Route(stream.url) {
                case .local: routeName = "На iPhone"
                case .bandcamp: routeName = "Bandcamp"
                case .collection: routeName = "Коллекция Bandcamp"
                case .relay: routeName = "Vasyan · SoundCloud"
                case .direct: routeName = "YouTube"
                }
                note(routeName + (stream.url.pathExtension == "m3u8" ? " · HLS" : ""))
                if stream.url.isFileURL && (sound.active || needsBoost) {
                    configureSound()
                    if graph == nil { resume() }
                } else {
                    resume()
                    configureSound()
                }
            } catch {
                guard !Task.isCancelled else { return }
                if lastResort, let status = (error as? ServiceError)?.status {
                    note("Резервный запрос · HTTP \(status)")
                }
                if lastResort, failedRoute == .direct {
                    streamFailure("Не удалось воспроизвести найденную запись. Резервный источник тоже недоступен.")
                } else {
                    streamFailure(error.localizedDescription)
                }
            }
        }
    }

    // Keep only the last failure, without signed URLs, track names or userInfo.
    private static let failureFile = URL.cachesDirectory.appendingPathComponent("player-failure.txt")

    private func recordFailure(_ item: AVPlayerItem, notificationError: NSError? = nil) {
        var codes = [String]()
        func append(_ domain: String, _ code: Int) {
            let value = "\(domain) \(code)"
            if !codes.contains(value) { codes.append(value) }
        }
        for root in [notificationError, item.error as NSError?, player.error as NSError?] {
            var next = root
            for _ in 0..<6 {
                guard let error = next else { break }
                append(error.domain, error.code)
                next = error.userInfo[NSUnderlyingErrorKey] as? NSError
            }
        }
        for event in (item.errorLog()?.events ?? []).suffix(5) {
            append(event.errorDomain, event.errorStatusCode)
        }
        let details = codes.isEmpty ? "нет кода ошибки" : codes.joined(separator: " → ")
        let line = "AVPlayer · " + routeName + " · " + details
        note(line)
        try? (Date().ISO8601Format() + " " + line).write(to: Self.failureFile, atomically: true, encoding: .utf8)
    }

    private func watch(_ item: AVPlayerItem) {
        itemWatch = item.observe(\.status, options: [.initial, .new]) { [weak self] item, _ in
            Task { @MainActor in
                guard let self, self.player.currentItem === item else { return }
                if item.status == .failed {
                    self.recordFailure(item)
                    self.streamFailure("Аудио недоступно. Попробуй ещё раз или выбери другой трек.")
                }
                else if item.status == .readyToPlay {
                    let start = self.initialSeek
                    self.initialSeek = 0
                    if start > 0 { self.seek(start) } else { self.tick() }
                }
            }
        }
        NotificationCenter.default.publisher(for: AVPlayerItem.didPlayToEndTimeNotification, object: item)
            .receive(on: DispatchQueue.main).sink { [weak self] _ in
                guard let self, self.player.currentItem === item else { return }
                self.finished()
            }.store(in: &events)
        NotificationCenter.default.publisher(for: AVPlayerItem.failedToPlayToEndTimeNotification, object: item)
            .receive(on: DispatchQueue.main).sink { [weak self] notification in
                guard let self, self.player.currentItem === item else { return }
                self.recordFailure(item, notificationError: notification.userInfo?[AVPlayerItemFailedToPlayToEndTimeErrorKey] as? NSError)
                self.streamFailure("Поток прервался. Нажми повтор, чтобы начать заново.")
            }.store(in: &events)
    }

    private func fail(_ message: String) { finishStartup(.failed); pause(); error = message }

    private func tick() {
        if let end = sleepEnd, end <= Date() { sleepEnd = nil; pause() }
        guard graph != nil || player.currentItem != nil, initialSeek == 0 else { return }
        let time = graph?.seconds ?? player.currentTime().seconds
        if playing, time > position, time - position < 2 {
            finishStartup(.started)
            listened += time - position
            if listened >= 1 { failedInRow = 0 }
        }
        if time.isFinite { position = max(0, time) }
        if let length = player.currentItem?.duration.seconds, length.isFinite, length > 0, length != duration {
            duration = length
            publish()
        }
        prepareTransition()
        if transition == nil { mixIfReady() }
    }

    private func watchStartup() {
        guard startupWatch == nil, wantsPlayback, graph == nil else { return }
        startupWatch = Task { [weak self] in
            do { try await Task.sleep(for: .seconds(12)) } catch { return }
            guard let self, !Task.isCancelled, self.wantsPlayback, self.graph == nil,
                  self.player.timeControlStatus != .playing else { return }
            if self.streamURL == nil, self.failedRoute == nil, self.currentSource == .automatic,
               let song = self.track, !song.local, !song.publicBandcamp,
               self.network.currentPath.status != .unsatisfied {
                self.failedRoute = .direct
                self.load(self.index, seconds: self.position, fallback: true, lastResort: true)
                return
            }
            self.streamFailure("Не удалось запустить трек за 12 секунд.")
        }
    }

    private func updateRate() {
        playing = graph?.node.isPlaying ?? (player.timeControlStatus == .playing)
        if playing {
            startupWatch?.cancel(); startupWatch = nil
            if listened >= 1 { failedInRow = 0 }
        } else if player.timeControlStatus == .waitingToPlayAtSpecifiedRate {
            watchStartup()
        }
        if playing, let song = track, recent.first?.id != song.id {
            recent = [song] + recent.filter { $0.id != song.id }.prefix(17)
        }
        loading = request != nil || player.timeControlStatus == .waitingToPlayAtSpecifiedRate
        publish()
    }

    private func route(_ action: String, seconds: Double? = nil) -> Bool {
        guard let lan, lan.remoteSong != nil else { return false }
        lan.command(action, seconds: seconds)
        return true
    }
    func publish() {
        let visible = lan?.remoteSong ?? track
        MPRemoteCommandCenter.shared().likeCommand.isEnabled = account?.uid != nil && visible?.local == false
        if let song = lan?.remoteSong, let packet = lan?.remote {
            MPRemoteCommandCenter.shared().nextTrackCommand.isEnabled = true
            MPNowPlayingInfoCenter.default().nowPlayingInfo = [
                MPMediaItemPropertyTitle: song.title, MPMediaItemPropertyArtist: song.artist,
                MPMediaItemPropertyPlaybackDuration: (packet.durationMs ?? 0) / 1000,
                MPNowPlayingInfoPropertyElapsedPlaybackTime: (packet.positionMs ?? 0) / 1000,
                MPNowPlayingInfoPropertyPlaybackRate: packet.isPlaying == true ? 1.0 : 0.0
            ]
            return
        }
        prepareNext()
        guard let track else { MPNowPlayingInfoCenter.default().nowPlayingInfo = nil; return }
        MPRemoteCommandCenter.shared().nextTrackCommand.isEnabled = hasNext
        var info: [String: Any] = [
            MPMediaItemPropertyTitle: track.title, MPMediaItemPropertyArtist: track.artist,
            MPMediaItemPropertyPlaybackDuration: duration,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: position,
            MPNowPlayingInfoPropertyPlaybackRate: playing ? rate : 0
        ]
        info[MPMediaItemPropertyAlbumTitle] = track.album?.title
        info[MPNowPlayingInfoPropertyPlaybackQueueIndex] = index
        info[MPNowPlayingInfoPropertyPlaybackQueueCount] = queue.count
        info[MPMediaItemPropertyArtwork] = artwork
        MPNowPlayingInfoCenter.default().nowPlayingInfo = info
    }
}

extension Player {
    private func finished() {
        guard wantsPlayback else { return }
        wantsPlayback = false
        let sleeping = sleepEnd.map { $0 <= Date() } ?? false
        let loop = !sleeping && playlist.repeatMode == .one
        record(true, loop: loop)
        if sleeping { sleepEnd = nil; pause(); return }
        if loop { seek(0); backward = false; resume(); return }
        if adoptTransition() || promoteMix() { return }
        if hasNext { next() } else { pause(); seek(0) }
    }

    private func streamFailure(_ message: String) {
        #if LOCAL_PLAYBACK_CHECK
        if checkingLocal { fail(message); return }
        #endif
        guard error == nil, wantsPlayback else { return }
        if let track { streams.remove(track.id) }
        if streamURL?.host?.hasSuffix(".googlevideo.com") == true { streams.directFailed() }
        let route = streamURL.map(AudioSource.Route.init)
        if route == .local, !triedCachedCopy, let song = track, !song.local,
           let cached = AudioCache.shared.lookup(song, owner: queueOwner, source: currentSource),
           cached.url != streamURL {
            failedRoute = .local
            note("Проверяем копию в кэше")
            load(index, seconds: position, fallback: true)
            return
        }
        // A Bandcamp selection tries its own provider first. A fallback never loops back.
        let canRetry = track?.local == false && network.currentPath.status != .unsatisfied
        let fromCollection = track?.id.hasPrefix("bc:") == true
        let fromBandcamp = track?.publicBandcamp == true
        if let route, canRetry, !alternateFailed, route != .collection || fromCollection,
           route != .bandcamp || fromBandcamp, failedRoute != .direct, failedRoute != .relay,
           !(currentSource == .worker && route == .relay) {
            failedRoute = route
            note(route == .local ? "Проверяем онлайн-версию" : "Проверяем второй источник")
            load(index, seconds: position, fallback: true)
        } else if canRetry, currentSource == .automatic,
                  route == .direct || route == .relay || route == .bandcamp {
            failedRoute = route
            note("Проверяем Bandcamp")
            load(index, seconds: position, fallback: true, lastResort: true)
        } else {
            let recover = wantsPlayback && track?.local == false && network.currentPath.status == .unsatisfied
            if skipUnavailable && wantsPlayback && track?.local == false && listened < 1,
               network.currentPath.status == .satisfied, playlist.repeatMode != .one,
               failedInRow < 3, index + 1 < queue.count {
                finishStartup(.failed)
                failedInRow += 1
                note("Недоступный трек пропущен")
                load(index + 1)
                return
            }
            note(recover ? "Ждём сеть" : "Ошибка аудио")
            fail(message)
            reconnect = recover
        }
    }

    private func resetAudio() {
        cancelMix()
        preparation?.cancel(); preparation = nil
        graphClock = nil; graph?.stop(); graph = nil
        if let temporary { try? FileManager.default.removeItem(at: temporary) }
        measuredLevel = nil; db = nil
        temporary = nil; streamURL = nil; effectStatus = nil; routeName = ""
    }

    private var needsBoost: Bool { normalized && (measuredLevel?.gain ?? 1) > 1 }

    private func configureSound() {
        mixing?.audio.configure(sound, speed: rate, preserve: preservePitch)
        if let graph {
            graph.configure(sound, speed: rate, preserve: preservePitch)
            return
        }
        guard let url = streamURL, let song = track else { return }
        if let file = temporary ?? (url.isFileURL ? url : nil) {
            if sound.active || needsBoost { activateGraph(file) }
            return
        }
        guard sound.active || cacheMB > 0, preparation == nil else { return }
        let epoch = cacheEpoch
        effectStatus = "Подготовка аудио…"
        preparation = Task {
            defer { if !Task.isCancelled { preparation = nil } }
            do {
                if !sound.active {
                    try await Task.sleep(for: .seconds(3))
                    if network.currentPath.isConstrained || ProcessInfo.processInfo.isLowPowerModeEnabled {
                        effectStatus = nil
                        preparation = nil
                        return
                    }
                }
                let file = try await MediaFile.fetch(url)
                if Task.isCancelled { try? FileManager.default.removeItem(at: file); return }
                temporary = file
                if normalized || db == nil, let analysis = await Loudness.background(file) {
                    try Task.checkCancellation()
                    measuredLevel = analysis
                    db = analysis.db
                    adjustGain()
                    account?.reportVolume(song, db: analysis.db)
                }
                try Task.checkCancellation()
                effectStatus = nil
                if sound.active || needsBoost { activateGraph(file) }
                if cacheMB > 0 && epoch == cacheEpoch {
                    let r = AudioCache.Record(song: song, db: db, source: currentSource.rawValue,
                                              owner: queueOwner, ext: file.pathExtension)
                    try AudioCache.shared.save(file, record: r, limit: cacheMB * 1048576)
                    cacheVersion += 1
                    await Pictures.shared.save(song)
                }
            } catch {
                if !Task.isCancelled {
                    effectStatus = graph == nil ? "Не удалось подготовить аудио. Поток играет без эффектов." : "Не удалось сохранить кэш."
                }
            }
        }
    }

    private func activateGraph(_ file: URL) {
        guard graph == nil, error == nil else { return }
        do {
            let audio = try AudioGraph(file)
            let restart = wantsPlayback
            let now = player.currentTime().seconds
            let start = initialSeek > 0 ? initialSeek : now.isFinite ? now : position
            audio.configure(sound, speed: rate, preserve: preservePitch)
            audio.seek(start)
            audio.ended = { [weak self] in self?.finished() }
            if restart { try audio.engine.start() }
            cancelMix()
            player.pause()
            itemWatch = nil; events.removeAll()
            player.replaceCurrentItem(with: nil)
            graph = audio
            duration = audio.length; position = min(duration, start); initialSeek = 0
            adjustGain()
            note("Аудиоэффекты подключены")
            effectStatus = "Обработка звука на iPhone"
            if restart { resume() } else { updateRate() }
        } catch {
            effectStatus = "Эффекты недоступны для этого формата. Сохраняется обычное воспроизведение."
        }
    }
}
