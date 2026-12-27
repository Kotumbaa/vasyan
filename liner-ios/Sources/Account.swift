import Foundation
import Security
import Combine

private enum Vault {
    static var key: [String: Any] {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: Bundle.main.bundleIdentifier ?? "vasyan-ios",
         kSecAttrAccount as String: "worker-session"]
    }

    static func read() -> Session? {
        var query = key
        query[kSecReturnData as String] = true
        var result: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &result) == errSecSuccess,
              let data = result as? Data else { return nil }
        return try? JSONDecoder().decode(Session.self, from: data)
    }

    static func save(_ session: Session?) throws {
        var status: OSStatus
        if let session {
            let fields: [String: Any] = [
                kSecValueData as String: try JSONEncoder().encode(session),
                kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            ]
            status = SecItemUpdate(key as CFDictionary, fields as CFDictionary)
            if status == errSecItemNotFound {
                status = SecItemAdd(key.merging(fields) { _, new in new } as CFDictionary, nil)
            }
        } else {
            status = SecItemDelete(key as CFDictionary)
            if status == errSecItemNotFound { return }
        }
        guard status == errSecSuccess else {
            throw ServiceError(message: "Не удалось обновить связку ключей iPhone (\(status)).")
        }
    }
}

@MainActor final class Account: ObservableObject {
    @Published private(set) var session = Vault.read()
    @Published private(set) var favorites: [Track] = []
    @Published private(set) var busy = false
    @Published private(set) var synced = false
    @Published var problem: String?
    @Published var listVersion = 0
    @Published var historyFailed = false
    private var sendingHistory: Task<Void, Never>?
    private var retryHistory: Task<Void, Never>?
    private var retrySeconds = 15

    private func outbox(_ uid: String) -> HistoryOutbox {
        HistoryOutbox(folder: URL.applicationSupportDirectory.appendingPathComponent("PendingHistory")
            .appendingPathComponent(AudioCache.key(uid), isDirectory: true))
    }

    func enqueueHistory(_ event: Listen) {
        guard let uid, ListeningPolicy.enabled(uid) else { return }
        do {
            try outbox(uid).enqueue(event)
            flushHistory()
        } catch { historyFailed = true }
    }

    func flushHistory() {
        guard sendingHistory == nil, let uid, ListeningPolicy.enabled(uid) else { return }
        retryHistory?.cancel()
        retryHistory = nil
        let generation = epoch
        let box = outbox(uid)
        sendingHistory = Task {
            defer { if generation == epoch { sendingHistory = nil } }
            do {
                var invalid = Set<URL>()
                while generation == epoch && ListeningPolicy.enabled(uid) {
                    try Task.checkCancellation()
                    let batch = try box.files().filter { !invalid.contains($0) }
                    if batch.isEmpty {
                        historyFailed = !invalid.isEmpty
                        retrySeconds = 15
                        return
                    }
                    for file in batch {
                        guard generation == epoch, ListeningPolicy.enabled(uid) else { return }
                        try Task.checkCancellation()
                        do {
                            let event = try box.read(file)
                            try await authorized { try await self.api.record(event, token: $0) }
                            guard generation == epoch else { return }
                            try FileManager.default.removeItem(at: file)
                            remember(event)
                        } catch is DecodingError {
                            invalid.insert(file)
                        } catch let failure as ServiceError where failure.status == 400 || failure.status == 422 {
                            invalid.insert(file)
                        }
                    }
                }
            } catch {
                guard generation == epoch, !Task.isCancelled else { return }
                historyFailed = true
                let delay = retrySeconds
                retrySeconds = min(300, delay * 2)
                retryHistory = Task { [weak self] in
                    do { try await Task.sleep(for: .seconds(delay)) } catch { return }
                    guard self?.epoch == generation else { return }
                    self?.flushHistory()
                }
            }
        }
    }
    @Published private(set) var listening: [Entry] = []
    @Published private(set) var mixes: [CollectionItem] = []
    @Published private(set) var discoveryIssue: String?
    @Published private(set) var discoveryLoaded = false
    private var discoveryRequest = UUID()
    var taste: Taste { Taste(likes: favorites, history: listening) }

    func remember(_ event: Listen) {
        let entry = Entry(id: event.playbackSessionId, track: event.trackSnapshot, addedAt: nil,
                          completed: event.completed, skipped: event.skipped,
                          completionRate: event.completionRate, loopCount: event.loopCount)
        listening = [entry] + listening.prefix(59)
    }

    func refreshDiscovery(force: Bool = false) async {
        guard uid != nil else { return }
        let request = UUID()
        discoveryRequest = request
        discoveryIssue = nil
        do {
            let history = try await authorized { try await api.history($0, cursor: nil) }
            guard request == discoveryRequest else { return }
            listening = history.items
        } catch {
            guard request == discoveryRequest, !Task.isCancelled else { return }
            discoveryIssue = "Не удалось обновить историю аккаунта."
        }
        do {
            let latest = try await authorized { try await api.mixes($0, refresh: force) }
            guard request == discoveryRequest else { return }
            mixes = latest
        } catch {
            guard request == discoveryRequest, !Task.isCancelled else { return }
            discoveryIssue = "Не удалось обновить персональные миксы."
        }
        discoveryLoaded = true
    }

    func wave(_ mood: Mood, excluding ids: [String]) async throws -> [Track] {
        guard !taste.familiar.isEmpty else {
            throw ServiceError(message: discoveryIssue ?? "Для своей волны добавь любимые треки или дослушай несколько песен.")
        }
        let avoidRecent = UserDefaults.standard.object(forKey: "wave.avoidRecent") as? Bool ?? true
        var seen = Set<String>()
        let recent = avoidRecent ? listening.prefix(5).map { $0.track.id } : []
        let excluded = Array((recent + ids).filter { seen.insert($0).inserted }.prefix(150))
        let songs = try await authorized { try await api.batch(mood, excluding: excluded, token: $0) }
        return taste.select(songs, mood: mood, mixes: mixes, excluding: excluded)
    }
    private var ids = Set<String>()
    private var favoritesRevision = UUID()
    private var lastFavoritesSync = Date.distantPast
    private var syncingFavorites = false
    @Published private(set) var favoritesIssue: String?

    // Foreground refresh leaves the like button usable. A newer edit wins over a late response.
    func syncFavorites() async {
        guard uid != nil, !busy, !syncingFavorites,
              Date().timeIntervalSince(lastFavoritesSync) > 5 else { return }
        guard synced else { await reload(); return }
        let revision = favoritesRevision
        let generation = epoch
        syncingFavorites = true
        defer { if generation == epoch { syncingFavorites = false } }
        do {
            let latest = try await authorized(api.liked)
            guard revision == favoritesRevision, !busy else { return }
            if favorites != latest {
                favorites = latest
                ids = Set(latest.map(\.id))
                snapshot()
            }
            favoritesIssue = nil
            lastFavoritesSync = Date()
        } catch {
            if generation == epoch && revision == favoritesRevision && !Task.isCancelled {
                favoritesIssue = "Не удалось обновить избранное. Потяни вниз, чтобы повторить."
            }
        }
    }
    private var profileUpdated = Date.distantPast
    private var refresh: Task<Session, Error>?
    private(set) var epoch = UUID()
    private let api = Worker.live
    var uid: String? { session?.user.id }

    private func update(_ next: Session?) throws {
        try Vault.save(next)
        if uid != next?.user.id {
            if let file = favoritesFile { try? FileManager.default.removeItem(at: file) }
            profileUpdated = .distantPast
            refresh?.cancel()
            refresh = nil
            epoch = UUID()
            sendingHistory?.cancel()
            sendingHistory = nil
            retryHistory?.cancel()
            retryHistory = nil
            retrySeconds = 15
            favorites = []
            ids = []
            historyFailed = false
            discoveryRequest = UUID()
            listening = []
            mixes = []
            discoveryIssue = nil
            discoveryLoaded = false
            synced = false
            syncingFavorites = false
            favoritesIssue = nil
            lastFavoritesSync = .distantPast
            busy = false
        }
        problem = nil
        session = next
    }

    func login(_ name: String, _ password: String, register: String?) async throws {
        let next: Session
        if let register {
            next = try await api.register(email: name, name: register, password: password)
        } else {
            next = try await api.authenticate(["email": name, "password": password])
        }
        try update(next)
    }

    func logout() throws { try update(nil) }

    private func renewedToken(_ current: Session, generation: UUID) async throws -> String {
        guard generation == epoch else { throw CancellationError() }
        if current.accessToken == session?.accessToken {
            if refresh == nil {
                refresh = Task {
                    defer { if generation == epoch { refresh = nil } }
                    do {
                        let next = try await api.authenticate(["refreshToken": current.refreshToken], refresh: true)
                        guard epoch == generation, next.user.id == uid else { throw CancellationError() }
                        try update(next)
                        profileUpdated = Date()
                        return next
                    } catch let failure as ServiceError where failure.sessionExpired {
                        if epoch == generation { try logout(); problem = failure.message }
                        throw failure
                    }
                }
            }
            _ = try await refresh?.value
        }
        try Task.checkCancellation()
        guard generation == epoch, let token = session?.accessToken else { throw CancellationError() }
        return token
    }

    // Refresh returns the full profile even on workers that skip authentication for GET /me.
    func loadProfile() async throws -> Session.User {
        guard let current = session else { throw CancellationError() }
        if Date().timeIntervalSince(profileUpdated) < 60 { return current.user }
        _ = try await renewedToken(current, generation: epoch)
        guard let user = session?.user, user.id == current.user.id else { throw CancellationError() }
        return user
    }

    func authorized<T>(_ request: (String) async throws -> T) async throws -> T {
        guard let current = session else { throw ServiceError(message: "Войди в аккаунт Vasyan.") }
        let generation = epoch
        let result: T
        if let expiry = current.expiresAt, expiry <= (Date().timeIntervalSince1970 + 60) * 1000 {
            result = try await request(renewedToken(current, generation: generation))
        } else {
            do { result = try await request(current.accessToken) }
            catch let e as ServiceError where e.status == 401 {
                result = try await request(renewedToken(current, generation: generation))
            }
        }
        try Task.checkCancellation()
        guard generation == epoch else { throw CancellationError() }
        return result
    }

    private var favoritesFile: URL? {
        uid.map { URL.cachesDirectory.appendingPathComponent("liked-" + AudioCache.key($0)) }
    }
    private func snapshot() {
        if let file = favoritesFile { try? JSONEncoder().encode(favorites).write(to: file, options: .atomic) }
    }
    func reload() async {
        guard uid != nil, !busy else { return }
        favoritesRevision = UUID()
        busy = true
        let generation = epoch
        defer { if generation == epoch { busy = false } }
        do {
            if !synced, let file = favoritesFile, let data = try? Data(contentsOf: file),
               let cached = try? JSONDecoder().decode([Track].self, from: data) {
                favorites = cached; ids = Set(cached.map(\.id))
            }
            favorites = try await authorized(api.liked)
            snapshot()
            ids = Set(favorites.map(\.id))
            synced = true
            lastFavoritesSync = Date()
            favoritesIssue = nil
        } catch {
            if !Task.isCancelled && generation == epoch && !(error is CancellationError) {
                favoritesIssue = "Избранное не обновилось. Потяни вниз, чтобы повторить."
            }
        }
    }

    func contains(_ track: Track) -> Bool { ids.contains(track.id) }

    func importFavorites(_ songs: [Track]) async throws -> Int {
        guard !busy else { throw ServiceError(message: "Дождись обновления избранного.") }
        let generation = epoch
        favoritesRevision = UUID()
        busy = true
        defer { if generation == epoch { busy = false } }
        // Bulk upsert changes likedAt. Re-read likes to keep earlier additions in place.
        let existing = try await authorized(api.liked)
        ids = Set(existing.map(\.id))
        favorites = existing
        synced = true
        snapshot()
        let additions = Worker.newFavorites(songs, excluding: ids)
        guard !additions.isEmpty else { return 0 }
        do {
            try await authorized { try await api.addFavorites(additions, token: $0) }
        } catch {
            if generation == epoch { synced = false }
            throw error
        }
        favorites = additions + existing
        ids.formUnion(additions.map(\.id))
        snapshot()
        return additions.count
    }

    func toggle(_ track: Track) async {
        guard !busy else { return }
        let generation = epoch
        if !synced { await reload() }
        guard epoch == generation, synced else { problem = "Не удалось получить избранное."; return }
        favoritesRevision = UUID()
        busy = true
        defer { if generation == epoch { busy = false } }
        let add = !contains(track)
        do {
            try await authorized { try await api.setLiked(track, value: add, token: $0) }
            favorites.removeAll { $0.id == track.id }
            if add { favorites.insert(track, at: 0); ids.insert(track.id) }
            else { ids.remove(track.id) }
            snapshot()
        } catch { if epoch == generation { problem = error.localizedDescription } }
    }
}

extension Account {
    func reportVolume(_ song: Track, db: Double) {
        guard let uid, !song.local, db.isFinite, UserDefaults.standard.bool(forKey: "levels." + uid) else { return }
        let generation = epoch
        Task {
            guard generation == epoch else { return }
            _ = try? await authorized { token in
                let body = try JSONSerialization.data(withJSONObject: ["trackId": song.id, "loudnessDb": db])
                return try await api.call("stream/loudness", method: "POST", body: body, token: token)
            }
        }
    }

    func saveProfile(_ changes: [String:String]) async throws {
        let user = try await authorized { token in
            let data = try await api.call("users/me", method: "PATCH", body: JSONEncoder().encode(changes), token: token)
            return try JSONDecoder().decode(Session.User.self, from: data)
        }
        guard let current = session, user.id == uid else { throw CancellationError() }
        try update(.init(accessToken: current.accessToken, refreshToken: current.refreshToken, expiresAt: current.expiresAt, user: user))
        profileUpdated = Date()
    }
}
