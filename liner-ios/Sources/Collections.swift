import SwiftUI

struct LibraryTile: View {
    let title: String, icon: String, caption: String
    let colors: [Color]
    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            Image(systemName: icon).font(.title3.weight(.semibold))
                .frame(width: 40, height: 40).background(.white.opacity(0.16), in: Circle())
                .padding(.bottom, 12)
            Text(title).font(.headline).lineLimit(1).minimumScaleFactor(0.72)
            Text(caption).font(.caption.weight(.medium)).opacity(0.84)
        }.foregroundStyle(.white)
            .frame(maxWidth: .infinity, alignment: .leading).padding(16)
            .background(LinearGradient(colors: colors, startPoint: .topLeading, endPoint: .bottomTrailing),
                        in: RoundedRectangle(cornerRadius: 21, style: .continuous))
    }
}

struct CoverRail: View {
    let name: String
    let songs: [Track]
    @EnvironmentObject var player: Player
    @ScaledMetric private var width = 147.0
    var body: some View {
        if !songs.isEmpty {
            NavigationLink { SongPage(title: name, songs: songs) } label: {
                HStack(spacing: 8) {
                    Text(name).font(.title2.bold())
                    Image(systemName: "chevron.right").font(.footnote.bold()).foregroundStyle(.secondary)
                }
            }.buttonStyle(.plain)
            ScrollView(.horizontal, showsIndicators: false) {
                LazyHStack(alignment: .top, spacing: 13) {
                    ForEach(Array(songs.prefix(12).enumerated()), id: \.offset) { i, track in
                        Button { player.start(songs, at: i) } label: {
                            VStack(alignment: .leading, spacing: 3) {
                                Artwork(track: track, radius: 13, large: true)
                                    .overlay(alignment: .bottomTrailing) {
                                        if track.id == player.track?.id {
                                            Image(systemName: "waveform").font(.caption.bold())
                                                .padding(9).background(.thickMaterial, in: Circle()).padding(8)
                                        }
                                    }.padding(.bottom, 4)
                                Text(track.title).font(.subheadline.weight(.semibold))
                                Text(track.artist).font(.caption).foregroundStyle(.secondary)
                            }.frame(width: min(width, 206), alignment: .leading).lineLimit(1)
                        }.buttonStyle(.plain)
                            .contextMenu { QueueActions(song: track) }
                    }
                }.scrollTargetLayout()
            }.contentMargins(.horizontal, 18, for: .scrollContent).scrollTargetBehavior(.viewAligned)
                .padding(.horizontal, -18)
        }
    }
}

struct QueueActions: View {
    let song: Track
    @EnvironmentObject var player: Player
    @EnvironmentObject var account: Account
    var body: some View {
        Button("Слушать следующим", systemImage: "text.insert") { player.enqueue(song, next: true) }
        Button("В конец очереди", systemImage: "text.append") { player.enqueue(song, next: false) }
        if !song.local {
            if account.uid != nil {
                Button(account.contains(song) ? "Убрать из избранного" : "В избранное", systemImage: "heart") {
                    Task { await account.toggle(song) }
                }.disabled(account.busy)
            }
            ShareLink(item: song.shareText) { Label("Поделиться", systemImage: "square.and.arrow.up") }
        }
    }
}

// Resolve first. Saving is always a separate, explicit action after reviewing the matches.
struct ImportPage: View {
    @EnvironmentObject private var account: Account
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @ViewState private var confirmFavorites = false
    @ViewState private var importing = false
    private func importLikes() {
        let generation = account.epoch
        let reviewed = tracks
        importing = true
        Task {
            defer { importing = false }
            guard account.epoch == generation else { return }
            do {
                let count = try await account.importFavorites(reviewed)
                withAnimation(reduceMotion ? nil : .spring(duration: 0.32)) {
                    status = count == 0 ? "Все треки уже в избранном" : "Добавлено в избранное · \(count)"
                }
            } catch {
                if account.epoch == generation { status = error.localizedDescription }
            }
        }
    }

    @ViewState private var text = ""
    @ViewState private var tracks: [Track] = []
    @ViewState private var title = ""
    @ViewState private var status = ""
    @ViewState private var request: Task<Void, Never>?
    @FocusState private var typing: Bool

    private func resolve() {
        typing = false
        tracks = []; status = ""; title = ""
        request = Task {
            defer { request = nil }
            do {
                if let id = PlaylistLink.id(text) {
                    let item = try await Worker.live.details(id, kind: .playlist)
                    try Task.checkCancellation()
                    tracks = item.tracks ?? []
                    title = item.label
                    status = "Получено из каталога · \(tracks.count)"
                } else {
                    let queries = text.components(separatedBy: .newlines)
                        .map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
                    guard !queries.isEmpty, queries.count <= 50,
                          queries.allSatisfy({ !$0.contains("://") && $0.count <= 180 }) else {
                        status = "Вставь ссылку на публичный плейлист или список до 50 песен."
                        return
                    }
                    var seen = Set<String>()
                    for (i, q) in queries.enumerated() {
                        status = "Ищем · \(i+1) из \(queries.count)"
                        let match = try await Worker.live.search(q).first
                        try Task.checkCancellation()
                        if let match, seen.insert(match.id).inserted { tracks.append(match) }
                    }
                    status = "Совпадений без повторов · \(tracks.count) из \(queries.count)"
                }
            } catch { status = Task.isCancelled ? "Поиск остановлен" : error.localizedDescription }
        }
    }
    @ViewState private var save = false
    var body: some View {
        List {
            Section {
                TextField("Ссылка или список треков", text: $text, axis: .vertical)
                    .lineLimit(3...7).focused($typing).autocorrectionDisabled()
                    .textInputAutocapitalization(.never).disabled(request != nil)
                if let request {
                    Button("Остановить") { request.cancel() }
                } else { Button("Найти треки", action: resolve).disabled(text.isEmpty) }
            } footer: {
                Text("Публичный плейлист Spotify или YouTube Music. Можно вставить список «Артист — песня» по строке на трек. Запросы отправляются в Vasyan.")
            }
            if !status.isEmpty { Text(status).foregroundStyle(.secondary) }
            if !tracks.isEmpty && request == nil {
                Section {
                    Button("Сохранить в плейлист · \(tracks.count)", systemImage: "text.badge.plus") { save = true }
                    if account.uid != nil {
                        Button(importing ? "Сохраняем…" : "Добавить в избранное", systemImage: "heart") {
                            confirmFavorites = true
                        }.disabled(account.busy)
                            .confirmationDialog("Добавить треки в избранное?", isPresented: $confirmFavorites,
                                                titleVisibility: .visible) {
                                Button("Добавить новые треки", action: importLikes)
                            } message: {
                                Text("Порядок сохранится. Уже добавленные песни останутся на своих местах.")
                            }
                    }
                } footer: { Text("Проверь найденные версии. Смахни строку влево, чтобы исключить её.") }
                ForEach(Array(tracks.enumerated()), id: \.offset) { _, song in
                    HStack {
                        Artwork(track: song).frame(width: 44)
                        VStack(alignment: .leading) {
                            Text(song.title).font(.subheadline.bold())
                            Text(song.artist).font(.caption).foregroundStyle(.secondary)
                        }.lineLimit(2)
                    }
                }.onDelete { tracks.remove(atOffsets: $0) }
            }
        }.disabled(importing).navigationTitle("Импорт").onDisappear { request?.cancel() }
            .onChange(of: account.epoch) { confirmFavorites = false }
            .sheet(isPresented: $save) { AddSongs(songs: tracks, title: title) }
    }
}

struct Mosaic: View {
    let item: CollectionItem
    let width: CGFloat
    var body: some View {
        let urls = (item.coverUrls ?? []).compactMap(URL.init(string:)).filter { $0.scheme == "https" }
        if urls.count >= 4 {
            VStack(spacing: 0) {
                ForEach(0..<2) { row in
                    HStack(spacing: 0) {
                        ForEach(0..<2) { column in
                            AsyncImage(url: urls[row * 2 + column]) { image in
                                image.resizable().scaledToFill()
                            } placeholder: { Color.secondary.opacity(0.1) }
                            .frame(width: width/2, height: width/2).clipped()
                        }
                    }
                }
            }.clipShape(RoundedRectangle(cornerRadius: 15, style: .continuous))
        } else {
            Poster(item: item, size: width)
        }
    }
}
