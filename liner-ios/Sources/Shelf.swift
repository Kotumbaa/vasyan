import SwiftUI
import UniformTypeIdentifiers

struct Shelf: View {
    @EnvironmentObject var account: Account
    @EnvironmentObject var offline: Offline
    @ViewState private var lists: [CollectionItem] = []
    @ViewState private var create = false
    @ViewState private var files = false
    @ViewState private var issue: String?
    private func reload() async {
        guard account.uid != nil else { return }
        do { lists = try await account.authorized(Worker.live.playlists); issue = nil }
        catch { if !Task.isCancelled { issue = error.localizedDescription } }
    }
    @ViewState private var login = false
    private func shortcut(_ title: String, _ icon: String) -> some View {
        HStack(spacing: 12) {
            Image(systemName: icon).font(.title3).frame(width: 28)
            Text(title).foregroundStyle(.primary)
            Spacer()
            Image(systemName: "chevron.right").font(.caption.bold()).foregroundStyle(.secondary)
        }.frame(minHeight: 52)
    }
    private var tiles: some View {
        HStack(spacing: 12) {
            let likes = LibraryTile(title: "Избранное", icon: "heart.fill",
                caption: account.uid == nil ? "Войти" : "Треков · \(account.favorites.count)")
            if account.uid != nil {
                NavigationLink {
                    SongPage(title: "Любимые треки", songs: account.favorites)
                        .refreshable { await account.reload() }
                } label: { likes }
            } else {
                Button { login = true } label: { likes }
            }
            NavigationLink {
                SongPage(title: "На iPhone", songs: offline.items.map(\.track))
            } label: {
                LibraryTile(title: "На iPhone", icon: "arrow.down.circle.fill",
                    caption: "Треков · \(offline.items.count)")
            }
        }.buttonStyle(MusicPress())
    }

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 18) {
                tiles
                if let issue = account.favoritesIssue { Text(issue).font(.footnote).foregroundStyle(.secondary) }
                if !offline.pending.isEmpty || offline.remaining > 0 {
                    HStack {
                        ProgressView()
                        Text("Загрузка · \(max(offline.pending.count, offline.remaining))")
                        Spacer()
                        if offline.remaining > 0 { Button("Стоп") { offline.stopBatch() } }
                    }.font(.footnote)
                }
                VStack(spacing: 0) {
                    if account.uid != nil {
                        NavigationLink { History() } label: { shortcut("История", "clock") }
                        Divider()
                    }
                    NavigationLink { OfflineMix() } label: { shortcut("Офлайн-микс", "wifi.slash") }
                    Divider()
                    NavigationLink { ImportPage() } label: { shortcut("Импорт плейлиста", "square.and.arrow.down") }
                    Divider()
                    Button { files = true } label: { shortcut("Добавить из Файлов", "folder.badge.plus") }
                }.padding(.horizontal, 16).padding(.vertical, 4).windowMaterial(21)
                if account.uid != nil {
                    HStack {
                        Text("Плейлисты").font(.title2.bold())
                        Spacer()
                        Button { create = true } label: { Image(systemName: "plus.circle.fill").font(.title2) }
                            .accessibilityLabel("Создать плейлист")
                    }
                    if let issue { Text(issue).foregroundStyle(.secondary) }
                    if lists.isEmpty && issue == nil {
                        Button("Создать первый плейлист") { create = true }
                    }
                    LazyVGrid(columns: [GridItem(.flexible(), spacing: 14), GridItem(.flexible())],
                              alignment: .leading, spacing: 20) {
                        ForEach(lists) { list in
                            NavigationLink { OwnList(item: list) } label: {
                                VStack(alignment: .leading, spacing: 4) {
                                    GeometryReader { geo in Mosaic(item: list, width: geo.size.width) }
                                        .aspectRatio(1, contentMode: .fit).padding(.bottom, 4)
                                    Text(list.label).font(.subheadline.bold()).lineLimit(1)
                                    Text("Треков · \(list.trackCount ?? 0)").font(.caption).foregroundStyle(.secondary)
                                }.frame(maxWidth: .infinity, alignment: .leading)
                            }.buttonStyle(.plain)
                        }
                    }
                }
                CoverRail(name: "Добавлено на iPhone", songs: offline.items.map(\.track))
                Text("Загрузки и файлы видны всем аккаунтам на этом iPhone.")
                    .font(.caption).foregroundStyle(.secondary)
            }.padding(18)
        }.background { MusicBackdrop() }.navigationTitle("Медиатека")
            .sheet(isPresented: $login) { AccountPage() }
            .task { await account.syncFavorites() }
            .task(id: account.listVersion) { await reload() }
            .refreshable { await reload(); await account.reload() }
            .sheet(isPresented: $create) { AddSongs(songs: [], title: "") }
            .fileImporter(isPresented: $files, allowedContentTypes: [.audio], allowsMultipleSelection: true) { result in
                switch result {
                case .success(let urls): Task { for url in urls { await offline.importAudio(url) } }
                case .failure(let error): offline.message = error.localizedDescription
                }
            }
    }
}

struct History: View {
    @EnvironmentObject var account: Account
    @ViewState private var songs: [Track] = []
    @ViewState private var cursor: String?
    @ViewState private var busy = false
    private func load(_ next: String? = nil) async {
        guard !busy else { return }
        busy = true
        defer { busy = false }
        do {
            let page = try await account.authorized { try await Worker.live.history($0, cursor: next) }
            if next == nil { songs = [] }
            songs += page.items.map(\.track)
            cursor = page.nextCursor
        } catch { if !Task.isCancelled { account.problem = error.localizedDescription } }
    }
    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 13) {
                Text("Общая история аккаунта. Запись с этого iPhone включается в настройках аккаунта.")
                    .font(.footnote).foregroundStyle(.secondary)
                SongRows(songs: songs)
                if busy { ProgressView() }
                else if let cursor { Button("Загрузить ещё") { Task { await load(cursor) } } }
            }.padding(18)
        }.background { MusicBackdrop() }.navigationTitle("История").task(id: account.listVersion) { await load() }.refreshable { await load() }
    }
}

struct AddSongs: View {
    let songs: [Track]
    let title: String
    @EnvironmentObject var account: Account
    @Environment(\.dismiss) var dismiss
    @ViewState private var lists: [CollectionItem] = []
    @ViewState private var name = ""
    @ViewState private var issue: String?
    @ViewState private var busy = false

    private func save(_ item: CollectionItem?) {
        busy = true
        Task {
            defer { busy = false; account.listVersion += 1 }
            do {
                let selected: CollectionItem
                if let item { selected = item }
                else {
                    selected = try await account.authorized { try await Worker.live.saveList(nil, name: name, token: $0) }
                    lists.insert(selected, at: 0)
                    name = ""
                }
                if !songs.isEmpty {
                    try await account.authorized { try await Worker.live.add(songs, to: selected.id, token: $0) }
                }
                dismiss()
            } catch { issue = error.localizedDescription }
        }
    }
    var body: some View {
        NavigationStack {
            Form {
                if account.uid == nil { SignInPrompt() }
                else {
                    Section("Новый плейлист") {
                        TextField("Название", text: $name)
                        Button(songs.isEmpty ? "Создать" : "Создать и добавить") { save(nil) }
                            .disabled(name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    }
                    if busy { ProgressView() }
                    if let issue { Text(issue).foregroundStyle(.orange) }
                    if !lists.isEmpty {
                        Section("Добавить в существующий") {
                            ForEach(lists) { item in
                                Button { save(item) } label: { HStack { Poster(item: item); Text(item.label) } }
                            }
                        }
                    }
                }
            }.navigationTitle(songs.isEmpty ? "Плейлист" : "Добавить · \(songs.count)")
                .toolbar { Button("Закрыть") { dismiss() } }
                .task(id: account.uid) {
                    name = title
                    guard account.uid != nil, !songs.isEmpty else { return }
                    do { lists = try await account.authorized(Worker.live.playlists) }
                    catch { if !Task.isCancelled { issue = error.localizedDescription } }
                }
        }.disabled(busy).interactiveDismissDisabled(busy)
    }
}

struct OwnList: View {
    let item: CollectionItem
    @EnvironmentObject var account: Account
    @Environment(\.dismiss) var dismiss
    @ViewState private var entries: [Entry] = []
    @ViewState private var deleting = false
    @ViewState private var rename = false
    @ViewState private var edited: CollectionItem?
    @ViewState private var order = TrackOrder.original
    @ViewState private var title: String?
    @ViewState private var target: Entry?
    @ViewState private var filter = ""

    private func load() async {
        do {
            let (metadata, songs) = try await account.authorized { try await Worker.live.playlistDetails(item.id, token: $0) }
            entries = songs
            if let metadata { edited = metadata; title = metadata.label }
        } catch let error as ServiceError where error.status == 404 {
            dismiss()
        }
        catch { if !Task.isCancelled { account.problem = error.localizedDescription } }
    }
    private func edit(_ operation: @escaping () async throws -> Void) {
        Task {
            do { try await operation(); account.listVersion += 1 }
            catch { account.problem = error.localizedDescription }
        }
    }
    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 13) {
                let matched = filter.isEmpty ? entries : entries.filter {
                    $0.track.title.localizedStandardContains(filter) || $0.track.artist.localizedStandardContains(filter)
                }
                if filter.isEmpty {
                    Mosaic(item: edited ?? item, width: 208)
                        .frame(maxWidth: .infinity).padding(.vertical, 10)
                }
                let shown = order == .original ? matched : matched.sorted {
                    order == .added ? ($0.addedAt ?? "") > ($1.addedAt ?? "") : order.before($0.track, $1.track)
                }
                if let details = (edited ?? item).description, !details.isEmpty { Text(details).font(.subheadline) }
                SortMenu(order: $order, dates: true, counts: entries.contains { $0.track.playCount != nil })
                PlayListHeader(songs: shown.map(\.track), title: title ?? item.label)
                if entries.isEmpty { Text("Добавляй треки через меню ⋯ рядом с песней.") }
                SongRows(songs: shown.map(\.track), remove: { i in
                    if shown.indices.contains(i) { target = shown[i]; deleting = true }
                })
            }.padding(18)
        }.background { MusicBackdrop() }.navigationTitle(title ?? item.label)
            .searchable(text: $filter, prompt: "Найти в плейлисте")
            .task(id: account.listVersion) { await load() }.refreshable { await load() }
            .toolbar {
                Menu("Изменить") {
                    Button("Название, описание и доступ") { rename = true }
                    Button("Удалить плейлист", role: .destructive) { target = nil; deleting = true }
                }
            }
            .sheet(isPresented: $rename) {
                PlaylistEditor(list: edited ?? item) { edited = $0; title = $0.label }
            }
            .confirmationDialog(target == nil ? "Удалить плейлист из аккаунта?" : "Убрать трек из плейлиста?",
                                isPresented: $deleting, titleVisibility: .visible) {
                Button("Удалить", role: .destructive) {
                    let id = target?.id
                    edit {
                        try await account.authorized { try await Worker.live.remove(item.id, item: id, token: $0) }
                        if id == nil { dismiss() }
                    }
                }
            }
    }
}

struct SortMenu: View {
    @Binding var order: TrackOrder
    var dates = false
    var counts = false
    var body: some View {
        Menu {
            Picker("Порядок", selection: $order) {
                ForEach(TrackOrder.allCases, id: \.self) { key in
                    if (key != .added || dates) && (key != .popular || counts) { Text(key.rawValue).tag(key) }
                }
            }
        } label: { Label(order.rawValue, systemImage: "arrow.up.arrow.down") }.font(.subheadline)
    }
}

struct OfflineMix: View {
    @EnvironmentObject var offline: Offline
    @EnvironmentObject var player: Player
    @EnvironmentObject var account: Account
    @ViewState private var cached: [Track] = []
    var songs: [Track] {
        var seen = Set<String>()
        return (offline.items.map(\.track) + cached).filter { seen.insert($0.id).inserted }
    }
    var body: some View {
        SongPage(title: "Офлайн-микс", songs: songs)
            .task(id: "\(player.cacheVersion)|\(player.source.rawValue)|\(account.uid ?? "")") {
                cached = AudioCache.shared.tracks(owner: account.uid, source: player.source)
            }
    }
}

struct PlaylistEditor: View {
    let list: CollectionItem
    let saved: (CollectionItem) -> Void
    @EnvironmentObject var account: Account
    @Environment(\.dismiss) var dismiss
    @ViewState private var title = ""
    @ViewState private var details = ""
    @ViewState private var visible = false
    @ViewState private var busy = false
    @ViewState private var error: String?
    var body: some View {
        NavigationStack {
            Form {
                TextField("Название", text: $title)
                TextField("Описание", text: $details, axis: .vertical)
                Toggle("Публичный плейлист", isOn: $visible)
                if let error { Text(error).foregroundStyle(.orange) }
                Button("Сохранить") {
                    busy = true
                    Task {
                        defer { busy = false }
                        do {
                            let api = Worker.live
                            let result = try await account.authorized { token in
                                let body = try JSONEncoder().encode(PlaylistEdit(title: title, description: details, isPublic: visible))
                                let data = try await api.call("me/playlists/" + api.segment(list.id), method: "PATCH",
                                                              body: body, token: token)
                                return try JSONDecoder().decode(CollectionItem.self, from: data)
                            }
                            saved(result); account.listVersion += 1; dismiss()
                        } catch { self.error = error.localizedDescription }
                    }
                }.disabled(title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }.disabled(busy).navigationTitle("Плейлист")
                .onAppear { title = list.label; details = list.description ?? ""; visible = list.isPublic ?? false }
        }.interactiveDismissDisabled(busy)
    }
}
