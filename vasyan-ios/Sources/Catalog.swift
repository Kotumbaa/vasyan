import SwiftUI

struct Poster: View {
    let item: CollectionItem
    var size: CGFloat = 56
    var round = false
    var body: some View {
        AsyncImage(url: item.image) { $0.resizable().scaledToFill() } placeholder: {
            ZStack { Color.secondary.opacity(0.12); Image(systemName: round ? "person.fill" : "music.note.list").foregroundStyle(.secondary) }
        }.frame(width: size, height: size)
            .clipShape(RoundedRectangle(cornerRadius: round ? size/2 : min(14, size*0.16)))
    }
}

struct ArtistChoice: Identifiable {
    let artist: Track.Artist
    let song: Track?
    let id = UUID()
}

// Use inline links so names wrap naturally and VoiceOver sees a separate link per artist.
struct ArtistLinks: View {
    let artists: [Track.Artist]
    var song: Track? = nil
    @ViewState private var choice: ArtistChoice?

    private var label: AttributedString {
        var result = AttributedString()
        for (index, artist) in artists.enumerated() where !artist.name.isEmpty {
            if !result.characters.isEmpty { result += AttributedString(", ") }
            var part = AttributedString(artist.name)
            if song?.local != true { part.link = URL(string: "vasyan-artist://credit/\(index)") }
            result += part
        }
        return result
    }

    var body: some View {
        Text(label)
            .tint(.secondary)
            .environment(\.openURL, OpenURLAction { url in
                guard url.scheme == "vasyan-artist", let i = Int(url.lastPathComponent),
                      artists.indices.contains(i) else { return .discarded }
                choice = ArtistChoice(artist: artists[i], song: song)
                return .handled
            })
            .sheet(item: $choice) { ArtistPage(choice: $0) }
    }
}

struct ArtistPage: View {
    let choice: ArtistChoice
    @Environment(\.dismiss) private var dismiss
    @ViewState private var matches: [CollectionItem]?
    @ViewState private var issue: String?
    @ViewState private var retry = 0

    var body: some View {
        NavigationStack {
            if let id = choice.artist.id, !id.isEmpty, id != "unknown" {
                Detail(id: id, kind: .artist, song: choice.song, modal: true)
            } else if let matches, matches.count == 1, let match = matches.first,
                      match.label.localizedCaseInsensitiveCompare(choice.artist.name) == .orderedSame {
                Detail(id: match.id, kind: .artist, seed: match, song: choice.song, modal: true)
            } else {
                ScrollView {
                    LazyVStack(spacing: 14) {
                        if let issue {
                            Text(issue).foregroundStyle(.secondary)
                            Button("Повторить") { retry += 1 }
                        } else if let matches {
                            GroupRows(items: matches, kind: .artist)
                        } else { ProgressView() }
                    }.padding()
                }
                .navigationTitle(choice.artist.name).navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button("Закрыть", systemImage: "xmark") { dismiss() }.labelStyle(.iconOnly)
                    }
                }
                .task(id: retry) {
                    issue = nil
                    do {
                        let found = try await Worker.live.results(choice.artist.name, kind: .artist, source: .combined)
                        try Task.checkCancellation()
                        let options = found.hits.filter { $0.kind == .artist }.compactMap(\.item)
                            .filter { !$0.id.isEmpty && $0.id != "unknown" }
                        if options.isEmpty {
                            issue = found.unavailable.isEmpty ? "Исполнитель не найден" : "Не удалось загрузить исполнителя"
                        } else { matches = options }
                    } catch { if !Task.isCancelled { issue = error.localizedDescription } }
                }
            }
        }.tint(accent).presentationDragIndicator(.visible)
    }
}

struct ArtistRail: View {
    let items: [CollectionItem]
    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            LazyHStack(alignment: .top, spacing: 12) {
                ForEach(items) { item in
                    NavigationLink { Detail(id: item.id, kind: .artist, seed: item) } label: {
                        VStack(spacing: 7) {
                            Poster(item: item, size: 96, round: true)
                            Text(item.label).font(.subheadline.weight(.semibold)).lineLimit(2).multilineTextAlignment(.center)
                        }.frame(width: 106)
                    }.buttonStyle(MusicPress())
                }
            }.scrollTargetLayout()
        }.scrollTargetBehavior(.viewAligned)
    }
}

struct GroupRows: View {
    let items: [CollectionItem]
    let kind: Kind
    var body: some View {
        ForEach(items) { item in
            NavigationLink { Detail(id: item.id, kind: kind, seed: item) } label: {
                HStack(spacing: 14) {
                    Poster(item: item, round: kind == .artist)
                    Text(item.label).font(.headline).multilineTextAlignment(.leading)
                    Spacer()
                    Image(systemName: "chevron.right").foregroundStyle(.secondary)
                }
            }.buttonStyle(.plain)
        }
    }
}

struct ReleaseRail: View {
    let title: String
    let items: [CollectionItem]
    var body: some View {
        if !title.isEmpty { Text(title).font(.title3.bold()).padding(.top, 12).accessibilityAddTraits(.isHeader) }
        ScrollView(.horizontal, showsIndicators: false) {
            LazyHStack(alignment: .top, spacing: 14) {
                ForEach(items) { item in
                    NavigationLink { Detail(id: item.id, kind: .album, seed: item) } label: {
                        VStack(alignment: .leading, spacing: 5) {
                            Poster(item: item, size: 144).padding(.bottom, 3)
                            Text(item.label).font(.subheadline.weight(.semibold)).lineLimit(2)
                            if let year = item.year, year > 0 {
                                Text(String(year)).font(.caption).foregroundStyle(.secondary)
                            }
                        }.frame(width: 144, alignment: .leading).multilineTextAlignment(.leading)
                    }.buttonStyle(MusicPress())
                }
            }.scrollTargetLayout()
        }.scrollTargetBehavior(.viewAligned)
    }
}

private struct CatalogHeader: View {
    let item: CollectionItem
    let artist: Bool
    @ViewState private var expanded = false
    private var metadata: String {
        var parts = [String]()
        if artist, let listeners = item.monthlyListeners, !listeners.isEmpty { parts.append(listeners) }
        if !artist, let year = item.year, year > 0 { parts.append(String(year)) }
        let count = item.trackCount ?? item.tracks?.count ?? 0
        if count > 0 {
            let noun = (11...14).contains(count % 100) ? "треков" : count % 10 == 1 ? "трек" : (2...4).contains(count % 10) ? "трека" : "треков"
            parts.append("\(count) " + noun)
        }
        return parts.joined(separator: " · ")
    }

    var body: some View {
        VStack(spacing: 8) {
            Poster(item: item, size: artist ? 144 : 172, round: artist).padding(.bottom, 6)
            Text(item.label).font(.title.bold()).tracking(-0.5).accessibilityAddTraits(.isHeader)
            if !artist, let artists = item.artists, !artists.isEmpty {
                ArtistLinks(artists: artists, song: item.tracks?.first).font(.subheadline)
            }
            if !metadata.isEmpty { Text(metadata).font(.subheadline).foregroundStyle(.secondary) }
            if let text = (item.bio ?? item.description)?.trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty {
                Text(expanded || text.count <= 160 ? text : String(text.prefix(157)) + "…")
                    .font(.footnote).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    .padding(.top, 3)
                if text.count > 160 {
                    Button(expanded ? "Свернуть" : "Читать полностью") { expanded.toggle() }
                        .font(.footnote.weight(.semibold)).buttonStyle(.plain)
                }
            }
        }.frame(maxWidth: .infinity).multilineTextAlignment(.center).padding(.vertical, 6)
    }
}

struct Detail: View {
    let id: String
    let kind: Kind
    var seed: CollectionItem? = nil
    var song: Track? = nil
    var modal = false
    @Environment(\.dismiss) private var dismiss
    @EnvironmentObject private var account: Account
    @EnvironmentObject private var player: Player
    @EnvironmentObject private var offline: Offline
    @ViewState private var result: CollectionItem?
    @ViewState private var showAll = false
    @ViewState private var issue: String?
    private func reload() async {
        let sc = kind == .artist && id.hasPrefix("sc:user:")
        let name = seed?.label ?? song?.artists.first(where: { $0.id == id })?.name ?? ""
        if sc && result == nil && !name.isEmpty {
            result = localProfile(name, extra: [])
        }
        do {
            let item = try await Worker.live.details(id, kind: kind)
            try Task.checkCancellation()
            guard !sc || item.id == id else { throw URLError(.badServerResponse) }
            result = item
            issue = nil
        } catch {
            guard !Task.isCancelled else { return }
            guard sc && !name.isEmpty else { issue = error.localizedDescription; return }
            let matches = (try? await SoundCloud.fetch(name, http: Worker.live.http)) ?? []
            guard !Task.isCancelled else { return }
            result = localProfile(name, extra: matches)
            issue = nil
        }
    }

    private func localProfile(_ name: String, extra: [Track]) -> CollectionItem {
        var tracks = seed?.tracks ?? []
        if let song { tracks.append(song) }
        tracks += extra
        tracks += account.favorites
        tracks += player.queue
        tracks += offline.items.map(\.track)
        tracks += account.listening.map(\.track)
        return SoundCloud.profile(id: id, name: name, songs: tracks)
    }
    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 14) {
                if let item = result ?? seed {
                    CatalogHeader(item: item, artist: kind == .artist)
                    let tracks = item.tracks ?? []
                    PlayListHeader(songs: tracks, title: item.label, catalog: true)
                    if !tracks.isEmpty {
                        HStack {
                            Text(kind == .artist && !id.hasPrefix("sc:user:") ? "Популярные треки" : "Треки")
                                .font(.title3.bold()).accessibilityAddTraits(.isHeader)
                            Spacer()
                            if kind == .artist && tracks.count > 5 {
                                Button(showAll ? "Свернуть" : "Показать все") { showAll.toggle() }
                                    .buttonStyle(.plain).font(.subheadline).foregroundStyle(.secondary)
                                    .frame(minHeight: 44)
                            }
                        }.padding(.top, 6)
                        SongRows(songs: tracks, limit: kind == .artist && !showAll ? 5 : .max)
                    } else if result != nil {
                        Text("Нет доступных треков").font(.subheadline).foregroundStyle(.secondary)
                    }
                    if let albums = item.albums, !albums.isEmpty { ReleaseRail(title: "Альбомы", items: albums) }
                    if let singles = item.singles, !singles.isEmpty { ReleaseRail(title: "Синглы", items: singles) }
                }
                if let issue {
                    Text(issue).font(.subheadline).foregroundStyle(.secondary)
                    Button("Повторить") { Task { await reload() } }.buttonStyle(.plain)
                } else if result == nil { ProgressView().frame(maxWidth: .infinity) }
            }.padding(.horizontal, 18).padding(.vertical, 12)
        }.background(canvas.ignoresSafeArea()).tint(accent).foregroundStyle(.primary)
            .navigationTitle(kind == .artist ? "Исполнитель" : kind == .album ? "Альбом" : "Плейлист")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                if modal {
                    ToolbarItem(placement: .cancellationAction) {
                        Button("Закрыть", systemImage: "xmark") { dismiss() }.labelStyle(.iconOnly)
                    }
                }
            }
            .task(id: id) { if result == nil { await reload() } }.refreshable { await reload() }
    }
}

struct PlayListHeader: View {
    let songs: [Track]
    let title: String
    var catalog = false
    @EnvironmentObject var player: Player
    @ViewState private var add = false
    @ViewState private var download = false
    @EnvironmentObject var offline: Offline
    private func shuffled() {
        guard let index = songs.indices.randomElement() else { return }
        player.start(songs, at: index)
        player.shuffle()
    }

    private var play: some View {
        Button { player.start(songs) } label: {
            Label("Слушать", systemImage: "play.fill")
                .foregroundStyle(canvas).padding(.horizontal, 15).frame(minHeight: 44)
                .background(accent, in: Capsule())
        }
    }

    private var shuffle: some View {
        Button(action: shuffled) {
            Label("Перемешать", systemImage: "shuffle")
                .padding(.horizontal, 14).frame(minHeight: 44)
                .background(Color.primary.opacity(0.09), in: Capsule())
        }
    }

    @ViewBuilder private var extras: some View {
        Button("Скачать подборку", systemImage: "arrow.down.circle") { download = true }
            .disabled(offline.remaining > 0 || !offline.pending.isEmpty)
        Button("Добавить все в плейлист", systemImage: "text.badge.plus") { add = true }
    }

    var body: some View {
        if !songs.isEmpty {
            HStack(spacing: 8) {
                if catalog {
                    ViewThatFits(in: .horizontal) {
                        HStack(spacing: 8) { play; shuffle }.fixedSize()
                        VStack(spacing: 8) { play; shuffle }
                    }
                    if !songs.contains(where: \.local) {
                        Menu { extras } label: {
                            Image(systemName: "ellipsis").frame(width: 44, height: 44)
                                .background(Color.primary.opacity(0.09), in: Circle())
                        }.accessibilityLabel("Другие действия")
                    }
                } else {
                    play
                    Button(action: shuffled) { Image(systemName: "shuffle") }.accessibilityLabel("Перемешать")
                    Spacer()
                    if !songs.contains(where: \.local) { extras.labelStyle(.iconOnly) }
                }
            }.frame(maxWidth: .infinity)
                .font(.subheadline.weight(.semibold)).buttonStyle(MusicPress())
                .foregroundStyle(.primary).tint(accent)
                .sheet(isPresented: $add) { AddSongs(songs: songs, title: title) }
                .confirmationDialog("Скачать подборку?", isPresented: $download, titleVisibility: .visible) {
                    Button("Скачать") { offline.downloadAll(songs) }
                } message: {
                    Text("Треков · \(songs.count). Проверь Wi-Fi и оставь Vasyan открытым. Остановить очередь можно в медиатеке.")
                }
            let ids = Set(offline.items.map { $0.track.id })
            let count = songs.filter { ids.contains($0.id) }.count
            if !catalog || count > 0 {
                Text((catalog ? "" : "Треков · \(songs.count)") + (count > 0 ? "  На iPhone · \(count)" : ""))
                    .font(.caption.weight(.medium)).foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: catalog ? .center : .leading)
            }
        }
    }
}

struct SongPage: View {
    let title: String
    let songs: [Track]
    @ViewState private var order = TrackOrder.original
    @ViewState private var query = ""
    var body: some View {
        let matches = query.isEmpty ? songs : songs.filter {
            $0.title.localizedStandardContains(query) || $0.artist.localizedStandardContains(query)
        }
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 13) {
                let filtered = order == .original ? matches : matches.sorted(by: order.before)
                SortMenu(order: $order, counts: songs.contains { $0.playCount != nil })
                PlayListHeader(songs: filtered, title: title)
                SongRows(songs: filtered)
                if songs.isEmpty { ContentUnavailableView("Здесь пока пусто", systemImage: "music.note") }
                else if filtered.isEmpty { ContentUnavailableView.search }
            }.padding(18)
        }.background { MusicBackdrop() }.navigationTitle(title).searchable(text: $query, prompt: "В этой подборке")
    }
}

struct SongRows: View {
    let songs: [Track]
    var limit: Int = Int.max
    var onPlay: (() -> Void)? = nil
    var remove: ((Int) -> Void)?
    @EnvironmentObject var player: Player
    @EnvironmentObject var account: Account
    @EnvironmentObject var offline: Offline
    var body: some View {
        ForEach(Array(songs.prefix(limit).enumerated()), id: \.offset) { i, song in
            HStack(spacing: 0) {
                HStack(spacing: 12) {
                    Button { onPlay?(); player.start(songs, at: i) } label: {
                        Artwork(track: song).frame(width: 54)
                            .overlay {
                                if song.id == player.track?.id {
                                    RoundedRectangle(cornerRadius: 10).fill(.black.opacity(0.42))
                                    Image(systemName: player.playing ? "waveform" : "pause.fill")
                                        .symbolEffect(.variableColor.iterative, isActive: player.playing)
                                        .font(.body.bold()).foregroundStyle(.white)
                                }
                            }
                    }.accessibilityLabel("Слушать " + song.title)
                    VStack(alignment: .leading, spacing: 0) {
                        Button { onPlay?(); player.start(songs, at: i) } label: {
                            Text(song.title).font(.subheadline.weight(.semibold))
                                .foregroundStyle(player.track?.id == song.id ? accent : Color.primary)
                                .frame(maxWidth: .infinity, minHeight: 26, alignment: .leading)
                                .contentShape(Rectangle())
                        }
                        HStack(spacing: 5) {
                            if account.contains(song) { Image(systemName: "heart.fill").foregroundStyle(accent) }
                            if offline.pending.contains(song.id) { ProgressView().controlSize(.mini) }
                            else if offline.items.contains(where: { $0.track.id == song.id }) {
                                Image(systemName: "arrow.down.circle.fill")
                            }
                            ArtistLinks(artists: song.artists, song: song)
                        }.font(.caption).foregroundStyle(.secondary).frame(minHeight: 24)
                    }.multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true)
                }.buttonStyle(.plain)
                    .contextMenu { QueueActions(song: song) } preview: {
                        Artwork(track: song, radius: 20, large: true).frame(width: 248)
                    }
                SongMenu(song: song, remove: remove.map { action in { action(i) } }).id(song.id)
            }
        }
    }
}

struct SongMenu: View {
    @EnvironmentObject private var lan: Connect
    let song: Track
    var remove: (() -> Void)?
    @EnvironmentObject var player: Player
    @EnvironmentObject var account: Account
    @EnvironmentObject var offline: Offline
    @ViewState private var add = false
    @ViewState private var deleting = false
    @ViewState private var artist: ArtistChoice?
    @ViewState private var album = false
    @ViewState private var login = false
    var body: some View {
        Menu {
            Button("Слушать следующим", systemImage: "text.insert") { player.enqueue(song, next: true) }
            Button("В конец очереди", systemImage: "text.append") { player.enqueue(song, next: false) }
            if !song.local {
                Button(account.contains(song) ? "Убрать из избранного" : "В избранное", systemImage: "heart") {
                    if account.uid == nil { login = true }
                    else { Task { await account.toggle(song) } }
                }.disabled(account.busy)
                Button("Радио по треку", systemImage: "dot.radiowaves.left.and.right") { player.station(song) }
                if lan.peer != nil {
                    Button("Слушать на компьютере", systemImage: "laptopcomputer") { lan.playOnDesktop(song) }
                }
                ShareLink(item: song.shareText) { Label("Поделиться", systemImage: "square.and.arrow.up") }
                Button("В плейлист", systemImage: "text.badge.plus") { add = true }
                ForEach(Array(song.artists.enumerated()), id: \.offset) { _, credit in
                    Button(credit.name, systemImage: "person") {
                        artist = ArtistChoice(artist: credit, song: song)
                    }
                }
                if song.album?.id != nil { Button("Альбом", systemImage: "opticaldisc") { album = true } }
            }
            if offline.url(song) != nil {
                Button("Удалить с iPhone", systemImage: "trash", role: .destructive) { deleting = true }
            } else if !song.local {
                Button("Скачать", systemImage: "arrow.down.circle") { Task { await offline.download(song) } }
                    .disabled(offline.pending.contains(song.id))
            }
            if let remove { Button("Убрать из плейлиста", role: .destructive, action: remove) }
        } label: { Image(systemName: "ellipsis").frame(width: 44, height: 44) }
            .accessibilityLabel("Действия с треком")
            .sheet(isPresented: $login) { AccountPage() }
            .sheet(isPresented: $add) { AddSongs(songs: [song], title: "") }
            .sheet(item: $artist) { ArtistPage(choice: $0) }
            .sheet(isPresented: $album) { NavigationStack { Detail(id: song.album?.id ?? "", kind: .album, modal: true) }.presentationDragIndicator(.visible) }
            .confirmationDialog("Удалить локальную копию «\(song.title)»?", isPresented: $deleting, titleVisibility: .visible) {
                Button("Удалить", role: .destructive) { offline.delete(song) }
            }
    }
}
