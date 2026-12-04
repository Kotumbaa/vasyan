import AVFoundation
import MediaPlayer
import Combine
import UIKit

@MainActor final class PlaybackTime: ObservableObject {
    @Published var seconds = 0.0
}

@MainActor final class Player: ObservableObject {
    @Published private(set) var track: Track?
    @Published private(set) var playing = false
    @Published private(set) var loading = false
    // Only the expanded player needs half-second updates.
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
    @Published private(set) var rate: Float = 1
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
            player.currentItem?.audioTimePitchAlgorithm = preservePitch ? .spectral : .varispeed
        }
    }
    @Published var prefetch = UserDefaults.standard.object(forKey: "prefetch") as? Bool ?? true {
        didSet { UserDefaults.standard.set(prefetch, forKey: "prefetch"); prepareNext() }
    }
    private var db: Double?
    private(set) var level = 1.0
    private var ahead: Task<Void, Never>?
    private var nextSong: Track?
    private var resolved: (Track, Worker.Stream, Date)?
    private let player = AVPlayer()
    private var request: Task<Void, Never>?
    private var clock: Any?
    private var itemWatch: NSKeyValueObservation?
    private var rateWatch: NSKeyValueObservation?
    private var events = Set<AnyCancellable>()
    private var remoteTargets: [Any] = []

    var hasNext: Bool { playlist.next != nil || mood != nil }

    init() {
        clock = player.addPeriodicTimeObserver(forInterval: CMTime(seconds: 0.5, preferredTimescale: 600),
                                                queue: .main) { [weak self] _ in
            Task { @MainActor in self?.tick() }
        }
        rateWatch = player.observe(\.timeControlStatus, options: [.new]) { [weak self] _, _ in
            Task { @MainActor in self?.updateRate() }
        }
        let center = MPRemoteCommandCenter.shared()
        bind(center.playCommand) { $0.resume() }
        bind(center.pauseCommand) { $0.pause() }
        bind(center.togglePlayPauseCommand) { $0.toggle() }
        bind(center.previousTrackCommand) { $0.previous() }
        bind(center.nextTrackCommand) { $0.next() }
        remoteTargets.append(center.changePlaybackPositionCommand.addTarget { [weak self] event in
            guard let event = event as? MPChangePlaybackPositionCommandEvent else { return .commandFailed }
            let position = event.positionTime
            Task { @MainActor in self?.seek(position) }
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
            if let data = try? Data(contentsOf: snapshot),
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
            pause(); stopWave(); coverRequest?.cancel()
            ahead?.cancel(); nextSong = nil; resolved = nil
            events.removeAll(); itemWatch = nil; player.replaceCurrentItem(with: nil)
            track = nil; recent = []; playlist = PlaybackQueue(); owner = nil; listened = 0
            MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
            queueOwner = account.uid
            try? FileManager.default.removeItem(at: snapshot)
        }
    }

    func save() {
        guard playlist.current != nil else { return }
        let state = Snapshot(queue: playlist, time: position, uid: queueOwner)
        try? JSONEncoder().encode(state).write(to: snapshot, options: .atomic)
    }

    private func stopWave() {
        refill?.cancel(); refill = nil; mood = nil; waveProblem = nil; awaitingMore = false
    }

    func start(_ tracks: [Track], at i: Int = 0, wave: Mood? = nil, seconds: Double = 0) {
        guard tracks.indices.contains(i) else { return }
        record(false)
        stopWave()
        playlist.start(tracks, at: i)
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
        playlist.repeatMode = RepeatMode(rawValue: (playlist.repeatMode.rawValue + 1) % 3) ?? .off
        publish()
    }
    func volume(_ value: Double) { level = min(1, max(0, value)); adjustGain() }

    private func adjustGain() {
        player.volume = Float(level * (normalized ? Loudness.gain(db: db) : 1))
    }

    private func prepareNext() {
        let candidate = playlist.next.map { queue[$0] }
        let next = prefetch && playing && playlist.repeatMode != .one ? candidate : nil
        if !prefetch { resolved = nil }
        guard next != nextSong else { return }
        ahead?.cancel()
        nextSong = next
        guard let next, !next.local, Offline.shared.url(next) == nil,
              !(resolved?.0 == next && (resolved?.2 ?? .distantPast) > Date()) else { return }
        ahead = Task {
            do {
                try await Task.sleep(for: .seconds(1))
                let stream = try await Worker.live.resolve(next)
                try Task.checkCancellation()
                resolved = (next, stream, Date().addingTimeInterval(600))
            } catch { /* Normal playback retries on demand. */ }
        }
    }
    func speed(_ value: Float) { rate = value; if playing { player.rate = value }; publish() }
    func sleep(minutes: Int) {
        sleepEnd = minutes > 0 ? Date().addingTimeInterval(Double(minutes) * 60) : nil
    }
    func more() {
        guard let mood, let account, queue.count - index <= 4, refill == nil else { return }
        let ids = queue.map(\.id)
        waveProblem = nil
        refill = Task {
            do {
                let songs = try await account.authorized {
                    try await Worker.live.batch(mood, excluding: ids, token: $0)
                }
                try Task.checkCancellation()
                let recent = Set(queue.suffix(150).map(\.id))
                let fresh = songs.filter { !recent.contains($0.id) }
                guard !fresh.isEmpty else { throw ServiceError(message: "Пока нет новых треков.") }
                for song in fresh { playlist.add(song, next: false) }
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
        else if mood != nil { awaitingMore = true; more() }
        else if let next = playlist.next { load(next) }
    }

    private func record(_ ended: Bool) {
        defer { listened = 0; backward = false }
        guard let account, let song = track, !song.local, listened >= 1, owner == account.epoch,
              account.uid != nil, UserDefaults.standard.bool(forKey: "history." + (account.uid ?? "")) else { return }
        let epoch = account.epoch
        let ratio = min(1, listened / max(1, duration))
        let event = Listen(listeningSessionId: listeningSession, trackId: song.id, trackSnapshot: song,
                           playedDurationMs: Int(listened * 1000), trackDurationMs: Int(min(864000, duration) * 1000),
                           completionRate: ratio, completed: ended && ratio >= 0.8,
                           skipped: !ended && ratio < 0.3, hasSeekBackward: backward,
                           context: .init(type: mood == nil ? "ios" : "wave"))
        Task {
            guard epoch == account.epoch else { return }
            do { try await account.authorized { try await Worker.live.record(event, token: $0) } }
            catch { if epoch == account.epoch { account.historyFailed = true } }
        }
    }

    func previous() {
        if index > 0 && position < 4 { load(index - 1) }
        else if player.currentItem != nil { seek(0) }
        else if track != nil { load(index) }
    }

    func toggle() { if playing || loading { pause() } else { resume() } }

    func pause() {
        interrupted = false; awaitingMore = false
        request?.cancel()
        request = nil
        player.pause()
        loading = false
        updateRate()
    }

    func resume() {
        guard track != nil, request == nil else { return }
        if let end = sleepEnd, end <= Date() { sleepEnd = nil }
        if error != nil || player.currentItem == nil { load(index, seconds: position); return }
        if duration > 0 && position >= duration - 0.1 { seek(0) }
        do {
            #if os(iOS)
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.playback, mode: .default)
            try session.setActive(true)
            #endif
            player.defaultRate = rate
            player.play()
        } catch { fail(error.localizedDescription) }
    }

    func seek(_ seconds: Double) {
        guard seconds.isFinite, duration > 0 else { return }
        backward = backward || seconds < position
        position = min(max(0, seconds), duration)
        player.seek(to: CMTime(seconds: position, preferredTimescale: 600))
        publish()
    }

    private func load(_ i: Int, seconds: Double = 0) {
        record(false)
        owner = account?.epoch
        pause()
        initialSeek = seconds
        coverRequest?.cancel()
        artwork = nil
        itemWatch = nil
        events.removeAll()
        player.replaceCurrentItem(with: nil)
        let song = queue[i]
        playlist.index = i
        track = song
        position = 0
        duration = max(0, (song.durationMs ?? 0) / 1000)
        error = nil
        loading = true
        publish()
        more()
        coverRequest = Task {
            guard let image = await Pictures.shared.load(song, large: true), !Task.isCancelled else { return }
            artwork = MPMediaItemArtwork(boundsSize: image.size) { _ in image }
            publish()
        }
        request = Task {
            do {
                let stream: Worker.Stream
                if let file = Offline.shared.url(song) {
                    stream = .init(url: file, loudnessDb: Offline.shared.loudness(song))
                }
                else if song.local { throw ServiceError(message: "Добавь файл заново через медиатеку.") }
                else if let (match, cached, expiry) = resolved, match == song && expiry > Date() {
                    stream = cached; resolved = nil
                } else { stream = try await Worker.live.resolve(song) }
                try Task.checkCancellation()
                request = nil
                db = stream.loudnessDb
                adjustGain()
                let item = AVPlayerItem(url: stream.url)
                item.audioTimePitchAlgorithm = preservePitch ? .spectral : .varispeed
                player.replaceCurrentItem(with: item)
                watch(item)
                resume()
            } catch {
                if !Task.isCancelled { fail(error.localizedDescription) }
            }
        }
    }

    private func watch(_ item: AVPlayerItem) {
        itemWatch = item.observe(\.status, options: [.initial, .new]) { [weak self] item, _ in
            Task { @MainActor in
                guard let self, self.player.currentItem === item else { return }
                if item.status == .failed { self.fail("Аудио недоступно. Попробуй ещё раз или выбери другой трек.") }
                else if item.status == .readyToPlay {
                    self.tick()
                    if self.initialSeek > 0 { self.seek(self.initialSeek); self.initialSeek = 0 }
                }
            }
        }
        NotificationCenter.default.publisher(for: AVPlayerItem.didPlayToEndTimeNotification, object: item)
            .receive(on: DispatchQueue.main).sink { [weak self] _ in
                guard let self, self.player.currentItem === item else { return }
                self.record(true)
                if let end = self.sleepEnd, end <= Date() { self.sleepEnd = nil; self.pause(); return }
                if self.playlist.repeatMode == .one { self.seek(0); self.resume(); return }
                if self.hasNext { self.next() } else { self.pause(); self.seek(0) }
            }.store(in: &events)
        NotificationCenter.default.publisher(for: AVPlayerItem.failedToPlayToEndTimeNotification, object: item)
            .receive(on: DispatchQueue.main).sink { [weak self] _ in
                guard let self, self.player.currentItem === item else { return }
                self.fail("Поток прервался. Нажми повтор, чтобы начать заново.")
            }.store(in: &events)
    }

    private func fail(_ message: String) { pause(); error = message }

    private func tick() {
        if let end = sleepEnd, end <= Date() { sleepEnd = nil; pause() }
        guard player.currentItem != nil else { return }
        let time = player.currentTime().seconds
        if playing, time > position, time - position < 2 { listened += time - position }
        if time.isFinite { position = max(0, time) }
        if let length = player.currentItem?.duration.seconds, length.isFinite, length > 0, length != duration {
            duration = length
            publish()
        }
    }

    private func updateRate() {
        playing = player.timeControlStatus == .playing
        if playing, let song = track, recent.first?.id != song.id {
            recent = [song] + recent.filter { $0.id != song.id }.prefix(17)
        }
        loading = request != nil || player.timeControlStatus == .waitingToPlayAtSpecifiedRate
        publish()
    }

    private func publish() {
        prepareNext()
        guard let track else { return }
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
