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
    var body: some View {
        List {
            Section {
                if account.uid != nil {
                    NavigationLink {
                        SongPage(title: "Любимые треки", songs: account.favorites)
                            .refreshable { await account.reload() }
                    } label: { Label("Любимые треки", systemImage: "heart.fill") }
                    NavigationLink { History() } label: { Label("История", systemImage: "clock") }
                } else { SignInPrompt() }
            }
            Section {
                NavigationLink {
                    SongPage(title: "На iPhone", songs: offline.items.map(\.track))
                } label: { Label("На iPhone · \(offline.items.count)", systemImage: "arrow.down.circle.fill") }
                Button("Добавить из Файлов", systemImage: "folder.badge.plus") { files = true }
                if offline.remaining > 0 {
                    Text("В очереди на скачивание · \(offline.remaining)")
                    Button("Остановить очередь") { offline.stopBatch() }
                }
                if !offline.pending.isEmpty { Text("Скачивается · \(offline.pending.count)") }
            } footer: { Text("Файлы доступны всем аккаунтам на этом iPhone и остаются после выхода.") }
            if account.uid != nil {
                Section("Мои плейлисты") {
                    Button("Создать плейлист", systemImage: "plus") { create = true }
                    if let issue { Text(issue).foregroundStyle(.secondary) }
                    ForEach(lists) { list in
                        NavigationLink { OwnList(item: list) } label: {
                            HStack(spacing: 14) {
                                Poster(item: list)
                                VStack(alignment: .leading) {
                                    Text(list.label).font(.headline)
                                    Text("Треков · \(list.trackCount ?? 0)").font(.caption).foregroundStyle(.secondary)
                                }
                            }
                        }
                    }
                }
            }
        }.scrollContentBackground(.hidden).background(ink).navigationTitle("Медиатека")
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
        }.background(ink).navigationTitle("История").task { await load() }.refreshable { await load() }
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
    @ViewState private var name = ""
    @ViewState private var title: String?
    @ViewState private var target: Entry?

    private func load() async {
        do { entries = try await account.authorized { try await Worker.live.entries(item.id, token: $0) } }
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
                PlayListHeader(songs: entries.map(\.track), title: title ?? item.label)
                if entries.isEmpty { Text("Добавляй треки через меню ⋯ рядом с песней.") }
                SongRows(songs: entries.map(\.track)) { i in
                    if entries.indices.contains(i) { target = entries[i]; deleting = true }
                }
            }.padding(18)
        }.background(ink).navigationTitle(title ?? item.label)
            .task(id: account.listVersion) { await load() }.refreshable { await load() }
            .toolbar {
                Menu("Изменить") {
                    Button("Переименовать") { name = title ?? item.label; rename = true }
                    Button("Удалить плейлист", role: .destructive) { target = nil; deleting = true }
                }
            }
            .alert("Название плейлиста", isPresented: $rename) {
                TextField("Название", text: $name)
                Button("Сохранить") {
                    edit {
                        let updated = try await account.authorized {
                            try await Worker.live.saveList(item.id, name: name, token: $0)
                        }
                        title = updated.label
                    }
                }
                Button("Отмена", role: .cancel) {}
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
