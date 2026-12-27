import Foundation

enum ListeningPolicy {
    static func enabled(_ uid: String, defaults: UserDefaults = .standard) -> Bool {
        defaults.object(forKey: "history." + uid) as? Bool ?? true
    }

    static func resume(_ uid: String, defaults: UserDefaults = .standard) {
        defaults.removeObject(forKey: "history." + uid)
    }
}

struct Taste {
    let familiar: [Track]
    let skipped: Set<String>
    let known: Set<String>

    init(likes: [Track], history: [Entry]) {
        var seen = Set<String>()
        var blocked = Set<String>()
        var scores: [String: Int] = [:]
        for entry in history {
            let id = entry.track.id
            if seen.insert(id).inserted && entry.skipped == true { blocked.insert(id) }
            guard entry.skipped != true else { continue }
            if entry.completed == true || (entry.completionRate ?? 0) >= 0.5 {
                scores[id, default: 0] += 2 + min(5, max(0, entry.loopCount ?? 0))
            }
        }
        let liked = Set(likes.map(\.id))
        known = seen.union(liked)
        skipped = blocked
        for id in liked { scores[id, default: 0] += 3 }
        seen = blocked
        familiar = (history.map(\.track) + likes).filter {
            scores[$0.id] != nil && !$0.id.hasPrefix("file:") && seen.insert($0.id).inserted
        }.sorted { scores[$0.id, default: 0] > scores[$1.id, default: 0] }
    }

    var caption: String {
        var seen = Set<String>()
        let artists = familiar.compactMap { $0.artists.first?.name }.filter { !$0.isEmpty && seen.insert($0).inserted }
        if artists.isEmpty { return "Послушай несколько треков или добавь любимые в избранное" }
        return "По твоим вкусам · " + artists.prefix(2).joined(separator: ", ")
    }

    func select(_ remote: [Track], mood: Mood, mixes: [CollectionItem], excluding: [String]) -> [Track] {
        guard !familiar.isEmpty, !remote.isEmpty else { return [] }
        var seen = skipped.union(excluding)
        if mood == .discover { seen.formUnion(known) }
        let personal = familiar.filter { !seen.contains($0.id) }
        let suggestions = mixes.flatMap { $0.tracks ?? [] }.filter { !known.contains($0.id) && !seen.contains($0.id) }
        var result: [Track] = []
        func add(_ song: Track) {
            if result.count < 20 && !song.id.hasPrefix("file:") && seen.insert(song.id).inserted { result.append(song) }
        }
        // Keep the server's mood ranking. For the default station, alternate familiar songs,
        // new recommendations and tracks from the account's daily mixes.
        for (i, song) in remote.enumerated() {
            if mood == .all && i.isMultiple(of: 3) {
                if i / 3 < personal.count { add(personal[i / 3]) }
                add(song)
                if i / 3 < suggestions.count { add(suggestions[i / 3]) }
            } else {
                if mood == .favorite && i < personal.count { add(personal[i]) }
                add(song)
            }
        }
        return result
    }
}
