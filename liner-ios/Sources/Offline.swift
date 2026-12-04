import AVFoundation
import Combine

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

    private func write(_ next: [Saved]) throws {
        try JSONEncoder().encode(next).write(to: index, options: .atomic)
        items = next
    }

    func loudness(_ track: Track) -> Double? {
        items.first { $0.track.id == track.id }?.db
    }

    func delete(_ track: Track) {
        do {
            if let path = url(track) { try fm.removeItem(at: path) }
            try write(items.filter { $0.track.id != track.id })
            Task { await Pictures.shared.remove(track) }
        } catch { message = error.localizedDescription }
    }

    private func store(_ song: Track, at file: URL) throws {
        let prefix = home.path + "/"
        guard file.path.hasPrefix(prefix) else { throw URLError(.badURL) }
        let entry = Saved(track: song, path: String(file.path.dropFirst(prefix.count)),
                          db: levels.removeValue(forKey: song.id))
        do { try write([entry] + items.filter { $0.track.id != song.id }) }
        catch { try? fm.removeItem(at: file); throw error }
        if !song.local { Task { await Pictures.shared.save(song) } }
    }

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

    func downloadAll(_ tracks: [Track]) {
        guard batch == nil else { return }
        var seen = Set(items.map { $0.track.id }).union(pending)
        let missing = tracks.filter { !$0.local && seen.insert($0.id).inserted }
        guard !missing.isEmpty else { message = "Все треки уже сохранены или скачиваются."; return }
        remaining = missing.count
        batch = Task {
            defer { remaining = 0; batch = nil }
            for track in missing {
                while !pending.isEmpty && !Task.isCancelled { try? await Task.sleep(for: .seconds(1)) }
                guard !Task.isCancelled else { return }
                await download(track)
                remaining -= 1
                while pending.contains(track.id) && !Task.isCancelled { try? await Task.sleep(for: .seconds(1)) }
                if url(track) == nil { return }
            }
        }
    }

    func stopBatch() { batch?.cancel() }

    func download(_ song: Track) async {
        guard !song.local, url(song) == nil, pending.insert(song.id).inserted else { return }
        do {
            let stream = try await Worker.live.resolve(song)
            let url = stream.url
            levels[song.id] = stream.loudnessDb
            if url.pathExtension == "m3u8" {
                let config = AVAssetDownloadConfiguration(asset: AVURLAsset(url: url), title: song.title)
                let task = downloads.makeAssetDownloadTask(downloadConfiguration: config)
                task.taskDescription = try JSONEncoder().encode(song).base64EncodedString()
                task.resume()
                return
            }
            let (file, response) = try await Worker.live.http.download(from: url)
            guard (response as? HTTPURLResponse)?.statusCode == 200 else { throw URLError(.badServerResponse) }
            let ext = ["audio/mp4": "m4a", "audio/aac": "aac"][response.mimeType ?? ""] ?? "mp3"
            var dest = folder.appendingPathComponent(UUID().uuidString).appendingPathExtension(ext)
            try fm.moveItem(at: file, to: dest)
            do {
                guard try await AVURLAsset(url: dest).load(.isPlayable) else { throw URLError(.cannotDecodeContentData) }
                var flags = URLResourceValues()
                flags.isExcludedFromBackup = true
                try dest.setResourceValues(flags)
                if levels[song.id] == nil {
                    let file = dest
                    levels[song.id] = await Task.detached(priority: .utility) { try? Loudness.measure(file) }.value
                }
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
