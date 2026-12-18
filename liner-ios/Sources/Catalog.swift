import SwiftUI

struct Poster: View {
    let item: CollectionItem
    var size: CGFloat = 56
    var round = false
    var body: some View {
        AsyncImage(url: item.image) { $0.resizable().scaledToFill() } placeholder: {
            ZStack { WaveArt(); Image(systemName: "music.note.list").foregroundStyle(.white) }
        }.frame(width: size, height: size)
            .clipShape(RoundedRectangle(cornerRadius: round ? size/2 : size*0.16))
    }
}

struct GroupRows: View {
    let items: [CollectionItem]
    let kind: Kind
    var body: some View {
        ForEach(items) { item in
            NavigationLink { Detail(id: item.id, kind: kind) } label: {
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

struct Detail: View {
    let id: String
    let kind: Kind
    @ViewState private var result: CollectionItem?
    @ViewState private var issue: String?
    private func reload() async {
        do { result = try await Worker.live.details(id, kind: kind); issue = nil }
        catch { if !Task.isCancelled { issue = error.localizedDescription } }
    }
    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 14) {
                if let issue { Text(issue).foregroundStyle(.orange) }
                if let item = result {
                    Poster(item: item, size: 226, round: kind == .artist)
                        .shadow(color: .indigo.opacity(0.3), radius: 36).frame(maxWidth: .infinity)
                    Text(item.label).font(.title.bold()).multilineTextAlignment(.center).frame(maxWidth: .infinity)
                    if let info = item.description ?? item.bio, !info.isEmpty {
                        Text(info).foregroundStyle(.secondary).lineLimit(4)
                    }
                    let tracks = item.tracks ?? []
                    PlayListHeader(songs: tracks, title: item.label)
                    SongRows(songs: tracks)
                    if let albums = item.albums, !albums.isEmpty {
                        Text("Альбомы").font(.title2.bold()); GroupRows(items: albums, kind: .album)
                    }
                    if let singles = item.singles, !singles.isEmpty {
                        Text("Синглы").font(.title2.bold()); GroupRows(items: singles, kind: .album)
                    }
                } else if issue == nil { ProgressView().frame(maxWidth: .infinity) }
            }.padding(18)
        }.background(canvas).navigationBarTitleDisplayMode(.inline)
            .task(id: id) { if result == nil { await reload() } }.refreshable { await reload() }
    }
}

struct PlayListHeader: View {
    let songs: [Track]
    let title: String
    @EnvironmentObject var player: Player
    @ViewState private var add = false
    @ViewState private var download = false
    @EnvironmentObject var offline: Offline
    var body: some View {
        if !songs.isEmpty {
            HStack(spacing: 10) {
                Button("Слушать", systemImage: "play.fill") { player.start(songs) }
                    .buttonStyle(.borderedProminent).tint(accent).foregroundStyle(canvas).bold()
                Button {
                    player.start(songs, at: Int.random(in: songs.indices))
                    player.shuffle()
                } label: { Image(systemName: "shuffle") }.accessibilityLabel("Перемешать")
                Spacer()
                if !songs.contains(where: \.local) {
                    Button { download = true } label: { Image(systemName: "arrow.down.circle") }
                        .disabled(offline.remaining > 0 || !offline.pending.isEmpty).accessibilityLabel("Скачать подборку")
                        .confirmationDialog("Скачать подборку?", isPresented: $download, titleVisibility: .visible) {
                            Button("Скачать") { offline.downloadAll(songs) }
                        } message: {
                            Text("Треков · \(songs.count). Проверь Wi-Fi и оставь Vasyan открытым. Остановить очередь можно в медиатеке.")
                        }
                    Button { add = true } label: { Image(systemName: "text.badge.plus") }
                        .accessibilityLabel("Добавить все в плейлист")
                }
            }.controlSize(.regular).sheet(isPresented: $add) { AddSongs(songs: songs, title: title) }
            let ids = Set(offline.items.map { $0.track.id })
            let count = songs.filter { ids.contains($0.id) }.count
            Text("Треков · \(songs.count)" + (count > 0 ? "    На iPhone · \(count)" : ""))
                .font(.caption.weight(.medium)).foregroundStyle(.secondary)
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
        }.background(canvas).navigationTitle(title).searchable(text: $query, prompt: "В этой подборке")
    }
}

struct SongRows: View {
    let songs: [Track]
    var limit: Int = Int.max
    var remove: ((Int) -> Void)?
    @EnvironmentObject var player: Player
    @EnvironmentObject var account: Account
    @EnvironmentObject var offline: Offline
    var body: some View {
        ForEach(Array(songs.prefix(limit).enumerated()), id: \.offset) { i, song in
            HStack(spacing: 0) {
                Button { player.start(songs, at: i) } label: {
                    HStack(spacing: 12) {
                        Artwork(track: song).frame(width: 54)
                            .overlay {
                                if song.id == player.track?.id {
                                    RoundedRectangle(cornerRadius: 10).fill(.black.opacity(0.42))
                                    Image(systemName: player.playing ? "waveform" : "pause.fill")
                                        .symbolEffect(.variableColor.iterative, isActive: player.playing)
                                        .font(.body.bold()).foregroundStyle(.white)
                                }
                            }
                        VStack(alignment: .leading, spacing: 5) {
                            Text(song.title).font(.subheadline.weight(.semibold))
                                .foregroundStyle(player.track?.id == song.id ? accent : Color.primary)
                            HStack(spacing: 5) {
                                if account.contains(song) { Image(systemName: "heart.fill").foregroundStyle(accent) }
                                if offline.pending.contains(song.id) { ProgressView().controlSize(.mini) }
                                else if offline.items.contains(where: { $0.track.id == song.id }) {
                                    Image(systemName: "arrow.down.circle.fill")
                                }
                                Text(song.artist)
                                if song.id.hasPrefix("sc:") { Text("SoundCloud").font(.caption2.bold()) }
                                if song.id.hasPrefix("sp:") { Text("Spotify").font(.caption2.bold()) }
                            }.font(.caption).foregroundStyle(.secondary)
                        }.multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true)
                        Spacer(minLength: 0)
                    }.contentShape(Rectangle())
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
    @ViewState private var artist = false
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
                if song.artists.first?.id != nil {
                    Button("Артист", systemImage: "person") { artist = true }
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
            .sheet(isPresented: $artist) { NavigationStack { Detail(id: song.artists.first?.id ?? "", kind: .artist) } }
            .sheet(isPresented: $album) { NavigationStack { Detail(id: song.album?.id ?? "", kind: .album) } }
            .confirmationDialog("Удалить локальную копию «\(song.title)»?", isPresented: $deleting, titleVisibility: .visible) {
                Button("Удалить", role: .destructive) { offline.delete(song) }
            }
    }
}
