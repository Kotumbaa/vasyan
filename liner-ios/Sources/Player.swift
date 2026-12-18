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
    private var observers = Set<AnyCancellable>()
    private var interrupted = false
    private let snapshot = URL.applicationSupportDirectory.appendingPathComponent("queue.json")
    private var queueOwner: String?
    struct Snapshot: Codable { var queue: PlaybackQueue; var time: Double; var uid: String? }

    @Published var normalized = UserDefaults.standard.object(forKey: "normalize") as? Bool ?? true {
        didSet { UserDefaults.standard.set(normalized, forKey: "normalize"); adjustGain() }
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
            ahead?.cancel(); streams = StreamCache(); nextSong = nil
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
        if mb == 0 { cacheEpoch = UUID() }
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
    private var attempt = 0
    private var failedInRow = 0
    @Published var skipUnavailable = UserDefaults.standard.bool(forKey: "skipUnavailable") {
        didSet { UserDefaults.standard.set(skipUnavailable, forKey: "skipUnavailable") }
    }
    private var reconnect = false
    private let network = NWPathMonitor()
    weak var lan: Connect?
    private var db: Double?
    @Published private(set) var level = 1.0
    private var ahead: Task<Void, Never>?
    private var nextSong: Track?
    private var streams = StreamCache()
    private let player = AVPlayer()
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
                self.ahead?.cancel()
                self.nextSong = nil
                guard path.status == .satisfied else { return }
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
        clock = player.addPeriodicTimeObserver(forInterval: CMTime(seconds: 0.15, preferredTimescale: 600),
                                                queue: .main) { [weak self] _ in
            Task { @MainActor in self?.tick() }
        }
        rateWatch = player.observe(\.timeControlStatus, options: [.new]) { [weak self] _, _ in
            Task { @MainActor in self?.updateRate() }
        }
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

    private func bind(_ command: MPRemoteCommand, _ action: @escaping @MainActor (Player) -> Void) {
        remoteTargets.append(command.addTarget { [weak self] _ in
            Task { @MainActor in if let self { action(self) } }
            return .success
        })
    }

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
            ahead?.cancel(); nextSong = nil; streams = StreamCache()
            events.removeAll(); itemWatch = nil; player.replaceCurrentItem(with: nil)
            track = nil; recent = []; playlist = PlaybackQueue(); owner = nil; listened = 0
            MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
            eventsLog = []; queueOwner = account.uid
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

    private func adjustGain() {
        let gain = Float(level * (normalized ? Loudness.gain(db: db) : 1))
        player.volume = gain
        graph?.node.volume = gain
    }

    private func prepareNext() {
        let candidate = playlist.next.map { queue[$0] }
        let next = prefetch && playing && playlist.repeatMode != .one ? candidate : nil
        guard next != nextSong else { return }
        ahead?.cancel()
        nextSong = next
        guard let next, !next.local, Offline.shared.url(next) == nil,
              streams.lookup(next.id) == nil else { return }
        ahead = Task {
            do {
                try await Task.sleep(for: .seconds(1))
                if AudioCache.shared.lookup(next, owner: queueOwner, source: source) != nil { return }
                let stream = try await AudioSource.resolve(next, source: source, preferRelay: streams.preferRelayUntil > Date())
                try Task.checkCancellation()
                streams.store(stream, for: next.id)
            } catch { /* Normal playback retries on demand. */ }
        }
    }
    func speed(_ value: Float) {
        rate = min(2, max(0.5, value))
        UserDefaults.standard.set(rate, forKey: "rate")
        configureSound()
        if playing && graph == nil { player.rate = rate }
        publish()
    }
    func sleep(minutes: Int) {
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
        let epoch = account.epoch
        let ratio = min(1, listened / max(1, duration))
        let event = Listen(listeningSessionId: listeningSession, trackId: song.id, trackSnapshot: song,
                           playedDurationMs: Int(listened * 1000), trackDurationMs: Int(min(864000, duration) * 1000),
                           completionRate: ratio, completed: ended && ratio >= 0.8,
                           skipped: !ended && ratio < 0.3, hasSeekBackward: backward, loopCount: loop ? 1 : 0,
                           context: .init(type: radio ? "radio" : mood == nil ? "ios" : "wave"))
        Task {
            guard epoch == account.epoch else { return }
            do {
                try await account.authorized { try await Worker.live.record(event, token: $0) }
                account.remember(event)
            }
            catch { if epoch == account.epoch { account.historyFailed = true } }
        }
    }

    func previous() {
        if index > 0 && position < 4 { load(index - 1) }
        else if index == 0 && position < 4 && playlist.repeatMode == .all && !queue.isEmpty { load(queue.count - 1) }
        else if graph != nil || player.currentItem != nil { seek(0) }
        else if track != nil { load(index) }
    }

    func toggle() { if playing || loading { pause() } else { resume() } }

    func pause() {
        interrupted = false; awaitingMore = false; reconnect = false
        wantsPlayback = false
        graph?.pause(); graphClock = nil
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
                graphClock = Timer.publish(every: 0.15, on: .main, in: .common).autoconnect()
                    .sink { [weak self] _ in self?.tick() }
                updateRate()
                return
            }
            player.defaultRate = rate
            player.play()
        } catch { fail(error.localizedDescription) }
    }

    func seek(_ seconds: Double) {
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

    private func load(_ i: Int, seconds: Double = 0, fallback: Bool = false) {
        if !fallback { record(false) }
        attempt = fallback ? attempt + 1 : 0
        owner = account?.epoch
        pause()
        resetAudio()
        // The current selection also owns cached files when its direct stream fails.
        if !fallback { currentSource = source }
        initialSeek = seconds.isFinite ? max(0, seconds) : 0
        coverRequest?.cancel()
        artwork = nil
        itemWatch = nil
        events.removeAll()
        player.replaceCurrentItem(with: nil)
        let song = queue[i]
        playlist.index = i
        track = song
        position = initialSeek
        duration = max(0, (song.durationMs ?? 0) / 1000)
        error = nil
        loading = true; wantsPlayback = true
        publish()
        more()
        coverRequest = Task {
            guard let image = await Pictures.shared.load(song, large: true), !Task.isCancelled else { return }
            artwork = MPMediaItemArtwork(boundsSize: image.size) { _ in image }
            publish()
        }
        request = Task {
            do {
                if fallback && attempt > 1 { try await Task.sleep(for: .milliseconds((attempt - 1) * 1500)) }
                let stream: Worker.Stream
                if !fallback, let file = Offline.shared.url(song) {
                    stream = .init(url: file, loudnessDb: Offline.shared.loudness(song))
                }
                else if song.local { throw ServiceError(message: "Добавь файл заново через медиатеку.") }
                else if !fallback, let cached = AudioCache.shared.lookup(song, owner: queueOwner, source: currentSource) {
                    stream = cached
                }
                else if !fallback, currentSource == source, let hit = streams.lookup(song.id) {
                    stream = hit
                } else {
                    stream = try await AudioSource.resolve(song, source: fallback ? .worker : currentSource,
                                                           preferRelay: streams.preferRelayUntil > Date())
                    try Task.checkCancellation()
                    if currentSource == source { streams.store(stream, for: song.id) }
                }
                try Task.checkCancellation()
                request = nil
                db = stream.loudnessDb
                adjustGain()
                let item = AVPlayerItem(url: stream.url)
                item.audioTimePitchAlgorithm = preservePitch ? .spectral : .varispeed
                player.replaceCurrentItem(with: item)
                watch(item)
                streamURL = stream.url
                routeName = stream.url.isFileURL ? "На iPhone" : stream.url.host == Worker.host ? "Vasyan · SoundCloud" : "YouTube"
                note(routeName + (stream.url.pathExtension == "m3u8" ? " · HLS" : ""))
                resume()
                configureSound()
            } catch {
                if !Task.isCancelled { streamFailure(error.localizedDescription) }
            }
        }
    }

    private func watch(_ item: AVPlayerItem) {
        itemWatch = item.observe(\.status, options: [.initial, .new]) { [weak self] item, _ in
            Task { @MainActor in
                guard let self, self.player.currentItem === item else { return }
                if item.status == .failed { self.streamFailure("Аудио недоступно. Попробуй ещё раз или выбери другой трек.") }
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
            .receive(on: DispatchQueue.main).sink { [weak self] _ in
                guard let self, self.player.currentItem === item else { return }
                self.streamFailure("Поток прервался. Нажми повтор, чтобы начать заново.")
            }.store(in: &events)
    }

    private func fail(_ message: String) { pause(); error = message }

    private func tick() {
        if let end = sleepEnd, end <= Date() { sleepEnd = nil; pause() }
        guard graph != nil || player.currentItem != nil, initialSeek == 0 else { return }
        let time = graph?.seconds ?? player.currentTime().seconds
        if playing, time > position, time - position < 2 { listened += time - position }
        if time.isFinite { position = max(0, time) }
        if let length = player.currentItem?.duration.seconds, length.isFinite, length > 0, length != duration {
            duration = length
            publish()
        }
    }

    private func updateRate() {
        playing = graph?.node.isPlaying ?? (player.timeControlStatus == .playing)
        if playing { failedInRow = 0 }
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
        if hasNext { next() } else { pause(); seek(0) }
    }

    private func streamFailure(_ message: String) {
        guard error == nil else { return }
        if let track { streams.remove(track.id) }
        if streamURL?.host?.hasSuffix(".googlevideo.com") == true { streams.directFailed() }
        if attempt < 3 && track?.local == false && wantsPlayback && network.currentPath.status != .unsatisfied {
            note("Повтор через Vasyan · \(attempt + 1) из 3")
            load(index, seconds: position, fallback: true)
        } else {
            let recover = wantsPlayback && track?.local == false && network.currentPath.status == .unsatisfied
            if skipUnavailable && wantsPlayback && track?.local == false && listened < 1,
               network.currentPath.status == .satisfied, playlist.repeatMode != .one,
               failedInRow < 3, index + 1 < queue.count {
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
        preparation?.cancel(); preparation = nil
        graphClock = nil; graph?.stop(); graph = nil
        if let temporary { try? FileManager.default.removeItem(at: temporary) }
        temporary = nil; streamURL = nil; effectStatus = nil; routeName = ""
    }

    private func configureSound() {
        if let graph {
            graph.configure(sound, speed: rate, preserve: preservePitch)
            return
        }
        guard let url = streamURL, let song = track else { return }
        if let file = temporary ?? (url.isFileURL ? url : nil) {
            if sound.active { activateGraph(file) }
            return
        }
        guard sound.active || cacheMB > 0, preparation == nil else { return }
        let epoch = cacheEpoch
        effectStatus = "Подготовка аудио…"
        preparation = Task {
            defer { if !Task.isCancelled { preparation = nil } }
            do {
                if !sound.active { try await Task.sleep(for: .seconds(3)) }
                let file = try await MediaFile.fetch(url)
                if Task.isCancelled { try? FileManager.default.removeItem(at: file); return }
                temporary = file
                if db == nil {
                    let measured = await Task.detached(priority: .utility) { try? Loudness.measure(file) }.value
                    try Task.checkCancellation()
                    db = measured
                    adjustGain()
                    if let measured { account?.reportVolume(song, db: measured) }
                }
                effectStatus = nil
                if sound.active { activateGraph(file) }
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
