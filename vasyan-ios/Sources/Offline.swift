import AVFoundation
import Combine
#if LOCAL_PLAYBACK_CHECK
import CryptoKit
#endif

extension Track {
    var local: Bool { id.hasPrefix("file:") }
    static func song(id: String, title: String, artist: String, length: Double?, image: String? = nil) -> Track {
        Track(id: id, title: title, artists: [.init(id: nil, name: artist)], durationMs: length,
              album: nil, cover: image.map { Cover(url: $0, fallbackUrl: nil, width: nil, height: nil) },
              explicit: nil, audioVariant: nil, type: "track")
    }
}

// Downloads belong to this device. Relative paths survive reinstallation over the old app.
@MainActor final class Offline: NSObject, ObservableObject, AVAssetDownloadDelegate {
    static let shared = Offline()
    weak var account: Account?
    struct Saved: Codable { let track: Track; let path: String; var db: Double? }
    @Published private(set) var items: [Saved] = []
    @Published private(set) var pending: Set<String> = []
    @Published var message: String?
    @Published private(set) var remaining = 0
    private var batch: Task<Void, Never>?
    private let home = URL(fileURLWithPath: NSHomeDirectory(), isDirectory: true)
    private let folder = URL.applicationSupportDirectory.appendingPathComponent("Audio", isDirectory: true)
    private var index: URL { folder.appendingPathComponent("library.json") }
    private let fm = FileManager.default
    private var levels: [String: Double] = [:]
    private var destinations: [Int: URL] = [:]
    private lazy var downloads = AVAssetDownloadURLSession(
        configuration: .background(withIdentifier: "dev.vasyan.offline"),
        assetDownloadDelegate: self, delegateQueue: .main)

    override init() {
        super.init()
        do {
            try fm.createDirectory(at: folder, withIntermediateDirectories: true)
            if fm.fileExists(atPath: index.path) {
                items = try JSONDecoder().decode([Saved].self, from: Data(contentsOf: index))
                    .filter { fm.fileExists(atPath: home.appendingPathComponent($0.path).path) }
            }
        } catch { message = error.localizedDescription }
        downloads.getAllTasks { tasks in
            Task { @MainActor in
                for task in tasks where task.state == .running {
                    if let song = self.song(task) { self.pending.insert(song.id) }
                }
            }
        }
    }

    func url(_ track: Track) -> URL? {
        guard let item = items.first(where: { $0.track.id == track.id }) else { return nil }
        let path = home.appendingPathComponent(item.path).standardizedFileURL
        guard path.path.hasPrefix(home.path + "/"), fm.fileExists(atPath: path.path) else { return nil }
        return path
    }

    // A verified local copy can have a different catalogue ID. Keep the queue item unchanged.
    func savedAlternative(for track: Track) -> Worker.Stream? {
        guard !track.local, (track.durationMs ?? 0) > 0 else { return nil }
        let candidates = items.filter { AudioSource.canUseSavedCopy($0.track, for: track) }
            .sorted { track.durationDifference($0.track) < track.durationDifference($1.track) }
        for item in candidates {
            if let file = url(item.track) { return .init(url: file, loudnessDb: item.db) }
        }
        return nil
    }

    private func write(_ next: [Saved]) throws {
        try JSONEncoder().encode(next).write(to: index, options: .atomic)
        items = next
    }

    func loudness(_ track: Track) -> Double? {
        items.first { $0.track.id == track.id }?.db
    }

    func delete(_ track: Track) {
        guard !pending.contains(track.id) else { message = "Дождись окончания загрузки."; return }
        do {
            if let path = url(track) { try fm.removeItem(at: path) }
            try write(items.filter { $0.track.id != track.id })
            Task { await Pictures.shared.remove(track) }
        } catch { message = error.localizedDescription }
    }

    private func store(_ song: Track, at file: URL) throws {
        let prefix = home.path + "/"
        guard file.path.hasPrefix(prefix) else { throw URLError(.badURL) }
        let previous = url(song)
        let entry = Saved(track: song, path: String(file.path.dropFirst(prefix.count)),
                          db: levels.removeValue(forKey: song.id))
        do { try write([entry] + items.filter { $0.track.id != song.id }) }
        catch { try? fm.removeItem(at: file); throw error }
        if !song.local, let previous, previous.standardizedFileURL != file.standardizedFileURL {
            try? fm.removeItem(at: previous)
        }
        if !song.local { Task { await Pictures.shared.save(song) } }
    }

    #if LOCAL_PLAYBACK_CHECK
    // Developer-only transfer of an existing local recording for the restored selection.
    func acceptLocalRecording(_ song: Track, digest: String) async throws {
        guard !song.local, let ms = song.durationMs, ms > 0, url(song) == nil,
              pending.insert(song.id).inserted else { throw URLError(.cannotCreateFile) }
        defer { pending.remove(song.id) }
        let input = URL.cachesDirectory.appendingPathComponent("recording-" + AudioCache.key(song.id) + ".m4a")
        let props = try input.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
        guard props.isRegularFile == true, props.isSymbolicLink != true, let size = props.fileSize,
              (1...MediaFile.maxSize).contains(size) else { throw URLError(.badURL) }
        let hash = try await Task.detached {
            SHA256.hash(data: try Data(contentsOf: input, options: .mappedIfSafe))
                .map { String(format: "%02x", $0) }.joined()
        }.value
        guard hash == digest else { throw URLError(.cannotDecodeRawData) }
        let asset = AVURLAsset(url: input)
        let seconds = try await asset.load(.duration).seconds
        guard seconds.isFinite, abs(seconds * 1000 - ms) <= 2000,
              try await asset.load(.isPlayable), try await !asset.loadTracks(withMediaType: .audio).isEmpty
        else { throw URLError(.cannotDecodeContentData) }
        try Task.checkCancellation()
        var dest = folder.appendingPathComponent(UUID().uuidString).appendingPathExtension("m4a")
        try fm.copyItem(at: input, to: dest)
        do {
            var flags = URLResourceValues()
            flags.isExcludedFromBackup = true
            try dest.setResourceValues(flags)
            try store(song, at: dest)
        } catch { try? fm.removeItem(at: dest); throw error }
        try? fm.removeItem(at: input)
    }
    #endif

    func importAudio(_ source: URL) async {
        let access = source.startAccessingSecurityScopedResource()
        defer { if access { source.stopAccessingSecurityScopedResource() } }
        let id = UUID().uuidString
        let dest = folder.appendingPathComponent(id).appendingPathExtension(source.pathExtension)
        do {
            try await Task.detached { try FileManager.default.copyItem(at: source, to: dest) }.value
            let asset = AVURLAsset(url: dest)
            guard try await asset.load(.isPlayable) else { throw URLError(.cannotDecodeContentData) }
            let length = try await asset.load(.duration).seconds
            let tags = (try? await asset.load(.commonMetadata)) ?? []
            let title = try? await tags.first { $0.commonKey == .commonKeyTitle }?.load(.stringValue)
            let artist = try? await tags.first { $0.commonKey == .commonKeyArtist }?.load(.stringValue)
            levels["file:" + id] = await Task.detached(priority: .utility) { try? Loudness.measure(dest) }.value
            let song = Track.song(id: "file:" + id, title: title ?? source.deletingPathExtension().lastPathComponent,
                            artist: artist ?? "На iPhone", length: length.isFinite ? length * 1000 : nil)
            if let bytes = try? await tags.first(where: { $0.commonKey == .commonKeyArtwork })?.load(.dataValue) {
                await Pictures.shared.save(song, embedded: bytes)
            }
            try store(song, at: dest)
        } catch { try? fm.removeItem(at: dest); message = error.localizedDescription }
    }

    func downloadAll(_ tracks: [Track], replacing: Bool = false) {
        guard batch == nil else { return }
        var seen = replacing ? pending : Set(items.map { $0.track.id }).union(pending)
        let missing = tracks.filter { !$0.local && seen.insert($0.id).inserted }
        guard !missing.isEmpty else { message = "Все треки уже сохранены или скачиваются."; return }
        remaining = missing.count
        batch = Task {
            defer { remaining = 0; batch = nil }
            for track in missing {
                while !pending.isEmpty && !Task.isCancelled { try? await Task.sleep(for: .seconds(1)) }
                guard !Task.isCancelled else { return }
                let old = url(track)
                if replacing && old == nil { remaining -= 1; continue }
                await download(track, replacing: replacing)
                remaining -= 1
                while pending.contains(track.id) && !Task.isCancelled { try? await Task.sleep(for: .seconds(1)) }
                if url(track) == nil || (replacing && url(track) == old) { return }
            }
        }
    }

    func stopBatch() { batch?.cancel() }

    func download(_ song: Track, replacing: Bool = false) async {
        guard !song.local, replacing || url(song) == nil, pending.insert(song.id).inserted else { return }
        do {
            let epoch = account?.epoch
            let source = AudioSource.preference
            let file: URL
            if !replacing, let hit = AudioCache.shared.lookup(song, owner: account?.uid, source: source) {
                file = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString).appendingPathExtension(hit.url.pathExtension)
                try fm.copyItem(at: hit.url, to: file)
                levels[song.id] = hit.loudnessDb
            } else {
                var stream = try await AudioSource.resolve(song, source: source, collection: Bandcamp.saved(owner: account?.uid))
                var fetched: URL?
                if stream.url.host != Worker.host {
                    fetched = try? await MediaFile.fetch(stream.url)
                    try Task.checkCancellation()
                    if fetched == nil { stream = try await Worker.live.resolve(song) }
                }
                levels[song.id] = stream.loudnessDb
                do {
                    if let fetched { file = fetched }
                    else { file = try await MediaFile.fetch(stream.url) }
                } catch {
                    try Task.checkCancellation()
                    guard stream.url.pathExtension == "m3u8" else { throw error }
                    let config = AVAssetDownloadConfiguration(asset: AVURLAsset(url: stream.url), title: song.title)
                    let task = downloads.makeAssetDownloadTask(downloadConfiguration: config)
                    task.taskDescription = try JSONEncoder().encode(song).base64EncodedString()
                    task.resume()
                    return
                }
            }
            defer { try? fm.removeItem(at: file) }
            var dest = folder.appendingPathComponent(UUID().uuidString).appendingPathExtension(file.pathExtension)
            try fm.moveItem(at: file, to: dest)
            do {
                guard try await AVURLAsset(url: dest).load(.isPlayable) else { throw URLError(.cannotDecodeContentData) }
                var flags = URLResourceValues()
                flags.isExcludedFromBackup = true
                try dest.setResourceValues(flags)
                if let analysis = await Loudness.background(dest) {
                    levels[song.id] = analysis.db
                    if account?.epoch == epoch, let db = levels[song.id] { account?.reportVolume(song, db: db) }
                }
                try Task.checkCancellation()
                try store(song, at: dest)
            } catch { try? fm.removeItem(at: dest); throw error }
        } catch { message = error.localizedDescription }
        pending.remove(song.id)
    }

    private func song(_ task: URLSessionTask) -> Track? {
        guard let d = Data(base64Encoded: task.taskDescription ?? "") else { return nil }
        return try? JSONDecoder().decode(Track.self, from: d)
    }

    @available(iOS 18, *)
    nonisolated func urlSession(_ session: URLSession, assetDownloadTask: AVAssetDownloadTask,
                                willDownloadTo location: URL) {
        MainActor.assumeIsolated { destinations[assetDownloadTask.taskIdentifier] = location }
    }

    nonisolated func urlSession(_ session: URLSession, assetDownloadTask: AVAssetDownloadTask,
                                didFinishDownloadingTo location: URL) {
        MainActor.assumeIsolated { destinations[assetDownloadTask.taskIdentifier] = location }
    }

    nonisolated func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        MainActor.assumeIsolated {
            guard let track = song(task) else { return }
            pending.remove(track.id)
            let file = destinations.removeValue(forKey: task.taskIdentifier)
            if let error { message = error.localizedDescription; return }
            guard let file, fm.fileExists(atPath: file.path) else { message = "Не удалось сохранить поток."; return }
            do { try store(track, at: file) } catch { message = error.localizedDescription }
        }
    }
}
