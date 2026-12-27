import SwiftUI
import AVKit

struct PrivacySettings: View {
    let uid: String
    @EnvironmentObject var account: Account
    @ViewState private var previouslyDisabled = false
    @AppStorage private var levels: Bool
    struct Profile: Decodable {
        let isPublic, showHistory, showActivity, showLikedTracks, participateLeaderboards: Bool
    }
    @ViewState private var profile: Profile?
    @ViewState private var saving = false
    @ViewState private var issue: String?
    init(uid: String) {
        self.uid = uid
        _levels = AppStorage(wrappedValue: false, "levels." + uid)
        _previouslyDisabled = ViewState(initialValue: !ListeningPolicy.enabled(uid))
    }
    private func update(_ value: [String: Bool]? = nil) async {
        saving = true
        defer { saving = false }
        do {
            if let value {
                profile = try await account.authorized { token in
                    let data = try await Worker.live.call("users/me", method: "PATCH",
                        body: JSONEncoder().encode(value), token: token)
                    return try JSONDecoder().decode(Profile.self, from: data)
                }
            } else {
                let user = try await account.loadProfile()
                guard let visible = user.isPublic, let history = user.showHistory,
                      let activity = user.showActivity, let likes = user.showLikedTracks,
                      let rankings = user.participateLeaderboards else {
                    throw ServiceError(message: "Не удалось загрузить настройки видимости.")
                }
                profile = Profile(isPublic: visible, showHistory: history, showActivity: activity,
                                  showLikedTracks: likes, participateLeaderboards: rankings)
            }
            issue = nil
        } catch { issue = error.localizedDescription }
    }
    private func flag(_ title: String, _ name: String, _ state: Bool) -> some View {
        Toggle(title, isOn: Binding(get: { state }, set: { value in
            Task { await update([name: value]) }
        })).disabled(saving)
    }
    var body: some View {
        if let profile {
            Section("Видимость в Vasyan") {
                flag("Публичный профиль", "isPublic", profile.isPublic)
                flag("Активность", "showActivity", profile.showActivity)
                flag("Показывать историю другим", "showHistory", profile.showHistory)
                flag("Любимые треки", "showLikedTracks", profile.showLikedTracks)
                flag("Участие в рейтингах", "participateLeaderboards", profile.participateLeaderboards)
            }
        }
        Section {
            if previouslyDisabled {
                Text("Ты отключил запись истории на этом iPhone. Выбор сохранён.")
                Button("Возобновить запись для рекомендаций") {
                    ListeningPolicy.resume(uid)
                    account.flushHistory()
                    previouslyDisabled = false
                }
            } else {
                Label("История учитывается в рекомендациях", systemImage: "waveform")
            }
            if account.historyFailed { Text("Часть прослушиваний не удалось отправить.") }
            if let issue { Text(issue).foregroundStyle(.orange) }
        } footer: {
            Text("При записи истории Vasyan получает название трека, время прослушивания, пропуски и повторы. Аудио из «Файлов» исключено. Видимость истории настраивается отдельно.")
        }.task { await update() }
        Section {
            Toggle("Отправлять замеры громкости", isOn: $levels)
        } footer: { Text("Сервер Vasyan получит ID онлайн-трека и оценку громкости от твоего аккаунта.") }
    }
}

struct ShuffleButton: View {
    @EnvironmentObject var player: Player
    var body: some View {
        Button(action: player.shuffle) { Image(systemName: "shuffle").font(.body.bold()) }
            .tint(player.playlist.shuffled ? mint : .white.opacity(0.65)).accessibilityLabel("Перемешать")
    }
}

struct RepeatButton: View {
    @EnvironmentObject var player: Player
    var body: some View {
        Button(action: player.cycle) {
            Image(systemName: player.playlist.repeatMode == .one ? "repeat.1" : "repeat").font(.body.bold())
        }.tint(player.playlist.repeatMode == .off ? .white.opacity(0.65) : mint).accessibilityLabel("Повтор")
    }
}

struct Routes: UIViewRepresentable {
    func makeUIView(context: Context) -> AVRoutePickerView {
        let view = AVRoutePickerView()
        view.tintColor = .white
        view.activeTintColor = UIColor(mint)
        return view
    }
    func updateUIView(_ uiView: AVRoutePickerView, context: Context) {}
}

struct PlayerTools: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @EnvironmentObject var player: Player
    @EnvironmentObject var account: Account
    @EnvironmentObject var offline: Offline
    @ViewState private var queue = false
    @ViewState private var sound = false
    @Binding var lyrics: Bool
    var body: some View {
        HStack(spacing: 0) {
            Routes().frame(width: 44, height: 44)
            Spacer(minLength: 0)
            if player.track != nil {
                Button { withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.22)) { lyrics.toggle() } } label: {
                    Image(systemName: lyrics ? "quote.bubble.fill" : "quote.bubble")
                        .background(lyrics ? .white.opacity(0.16) : .clear, in: Circle())
                        .frame(width: 44, height: 44)
                }.accessibilityLabel(lyrics ? "Обложка" : "Текст")
                Spacer(minLength: 0)
            }
            Button { sound = true } label: {
                Image(systemName: "slider.vertical.3")
                    .foregroundStyle(player.sound.enabled ? mint : Color.white)
                    .frame(width: 44, height: 44)
            }.accessibilityLabel("Эквалайзер")
            Spacer(minLength: 0)
            Menu {
                Menu("Скорость · \(player.rate.formatted())×") {
                    ForEach([Float(0.5), 0.75, 0.8, 0.9, 1, 1.15, 1.25, 1.35, 1.5, 2], id: \.self) { speed in
                        Button("\(speed.formatted())×") { player.speed(speed) }
                    }
                }
                Menu("Таймер сна") {
                    ForEach([15, 30, 45, 60], id: \.self) { m in Button("\(m) мин") { player.sleep(minutes: m) } }
                    Button("Выключить") { player.sleep(minutes: 0) }
                }
            } label: {
                Image(systemName: player.sleepEnd == nil ? "timer" : "moon.fill")
                    .frame(width: 44, height: 44).foregroundStyle(player.sleepEnd == nil ? .white : mint)
            }.accessibilityLabel("Скорость и таймер сна")
            Spacer(minLength: 0)
            Button { queue = true } label: { Image(systemName: "list.bullet").frame(width: 44, height: 44) }.accessibilityLabel("Очередь")
        }.font(.system(size: 18, weight: .medium)).padding(.horizontal, 8).padding(.vertical, 4)
            .windowMaterial(26)
            .buttonStyle(MusicPress())
            .sheet(isPresented: $sound) { NavigationStack { SoundPanel().toolbar { Button("Готово") { sound = false } } } }
            .sheet(isPresented: $queue) { UpNext() }
        if let date = player.sleepEnd {
            Text("Пауза в \(date, style: .time)").font(.footnote).foregroundStyle(.secondary)
        }
        if let error = account.problem ?? offline.message ?? player.waveProblem {
            Button(error) { account.problem = nil; offline.message = nil; player.waveProblem = nil }
                .foregroundStyle(.orange)
        }
    }
}

struct UpNext: View {
    @EnvironmentObject var player: Player
    @Environment(\.dismiss) var dismiss
    var body: some View {
        NavigationStack {
            ScrollViewReader { proxy in
                List {
                    ForEach(Array(player.queue.enumerated()), id: \.offset) { i, song in
                        HStack {
                            Button { player.jump(i) } label: { Artwork(track: song).frame(width: 42) }
                                .accessibilityLabel("Слушать " + song.title)
                            VStack(alignment: .leading) {
                                Button { player.jump(i) } label: {
                                    Text(song.title).font(.subheadline.bold())
                                        .frame(maxWidth: .infinity, alignment: .leading)
                                        .contentShape(Rectangle())
                                }
                                ArtistLinks(artists: song.artists, song: song).font(.caption).foregroundStyle(.secondary)
                            }.lineLimit(1)
                            if i == player.index { Image(systemName: "waveform") }
                        }.buttonStyle(.plain).foregroundStyle(i == player.index ? mint : .white)
                            .deleteDisabled(i == player.index).id(i)
                    }.onDelete { ids in for i in ids.sorted(by: >) { player.remove(i) } }
                    .onMove { ids, destination in
                        if let i = ids.first { player.move(i, to: destination > i ? destination - 1 : destination) }
                    }
                }.onAppear { proxy.scrollTo(player.index, anchor: .center) }
            }.navigationTitle("Очередь").toolbar {
                EditButton()
                Button("Закрыть") { dismiss() }
            }
        }
    }
}

// Re-evaluate the lyrics when AVPlayer reports a different recording than the catalog.
private struct LyricEdition: Hashable {
    let id: String
    let seconds: Double
    init(_ song: Track?, duration: Double) {
        id = song?.id ?? ""
        let expected = (song?.durationMs ?? 0) / 1000
        seconds = duration > 0 && duration.isFinite && (expected == 0 || abs(duration - expected) > 5)
            ? duration.rounded() : expected
    }

    private struct Saved: Codable { let seconds: Double; let lines: [Lyric] }
    private var name: String { "lyrics-" + AudioCache.key(id) }
    private var cache: URL { URL.cachesDirectory.appendingPathComponent(name) }
    private var personal: URL { URL.applicationSupportDirectory.appendingPathComponent(name) }

    func read() -> [Lyric] {
        let decoder = JSONDecoder()
        if let data = try? Data(contentsOf: personal),
           let lines = try? decoder.decode([Lyric].self, from: data) { return lines }
        guard let data = try? Data(contentsOf: cache) else { return [] }
        if let saved = try? decoder.decode(Saved.self, from: data) {
            guard seconds <= 0 || abs(seconds - saved.seconds) <= 5 else { return [] }
            return saved.lines
        }
        // Keep LRC imported in earlier versions.
        return (try? decoder.decode([Lyric].self, from: data)) ?? []
    }

    func savePersonal(_ lines: [Lyric]) throws {
        try FileManager.default.createDirectory(at: personal.deletingLastPathComponent(), withIntermediateDirectories: true)
        try JSONEncoder().encode(lines).write(to: personal, options: .atomic)
    }

    func fetch(_ track: Track, replace: Bool = false) async throws -> [Lyric] {
        let found = try await Worker.live.syncedText(track, duration: seconds)
        try Task.checkCancellation()
        guard !found.isEmpty else { return [] }
        if !replace, let current = try? Data(contentsOf: personal),
           let lines = try? JSONDecoder().decode([Lyric].self, from: current) { return lines }
        try? JSONEncoder().encode(Saved(seconds: seconds, lines: found)).write(to: cache, options: .atomic)
        // Explicit searches can preview another timing without deleting a user's own LRC.
        return found
    }
}

struct InlineLyrics: View {
    @ObservedObject var clock: PlaybackTime
    @EnvironmentObject var player: Player
    @Environment(\.dismiss) var dismiss
    @ViewState private var lines: [Lyric] = []
    @ViewState private var status = ""
    @ViewState private var manualUntil = Date.distantPast
    @ViewState private var offset = 0.0
    @ViewState private var refresh = UUID()
    @ViewState private var localConsent: String?
    @ViewState private var reloadID: String?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @ViewState private var draft = ""
    @ViewState private var editing: Track?
    private func delay(_ value: Double) {
        offset = value
        if let id = player.track?.id { UserDefaults.standard.set(value, forKey: "lyricDelay." + id) }
    }
    private var active: Int? {
        Lyric.active(lines, at: clock.seconds + Lyric.displayLead, offset: offset)
    }
    @ViewBuilder private var lyricActions: some View {
        Button("Вставить текст с временем (LRC)") { draft = ""; editing = player.track }
        Button("Найти заново") {
            reloadID = player.track?.id; refresh = UUID()
        }
        Button("Раньше на 0,1 с") { delay(offset - 0.1) }
        Button("Позже на 0,1 с") { delay(offset + 0.1) }
        Button("Сбросить сдвиг") { delay(0) }
        if offset != 0 { Text("\(offset, specifier: "%+.1f") с") }
    }
    var body: some View {
        let edition = LyricEdition(player.track, duration: player.duration)
        VStack(spacing: 0) {
            if let song = player.track, song.local, localConsent != song.id, lines.isEmpty {
                Button("Передать название и артиста в Vasyan и LRCLIB для поиска текста") {
                    localConsent = song.id; refresh = UUID()
                }.font(.footnote)
            }
            ScrollViewReader { proxy in
                ScrollView(showsIndicators: false) {
                    LazyVStack(alignment: .leading, spacing: 22) {
                        if !status.isEmpty { Text(status).contextMenu { lyricActions } }
                        let current = active
                        ForEach(Array(lines.enumerated()), id: \.offset) { i, line in
                            Text(line.text).font(.system(.title2, design: .rounded, weight: .bold))
                                .foregroundStyle(line.time == nil ? .white : current == i ? .white : Color.white.opacity(0.5))
                                .scaleEffect(current == i ? 1 : 0.965, anchor: .leading)
                                .animation(reduceMotion ? nil : .spring(duration: 0.18), value: current == i)
                                .contextMenu {
                                    lyricActions
                                    if let t = line.time {
                                        Button("Эта строка звучит сейчас") {
                                            manualUntil = .distantPast
                                            delay(clock.seconds + Lyric.displayLead - t)
                                        }
                                    }
                                }
                                .onTapGesture { if let t = line.time { manualUntil = .distantPast; player.seek(t + offset) } }.id(i)
                        }
                    }.padding(.vertical, 70).frame(maxWidth: .infinity, alignment: .leading)
                }.simultaneousGesture(DragGesture().onChanged { _ in manualUntil = Date().addingTimeInterval(3.5) })
                .task(id: manualUntil) {
                    guard manualUntil != .distantPast else { return }
                    try? await Task.sleep(for: .seconds(3.5))
                    if !Task.isCancelled, let active {
                        withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.32)) {
                            proxy.scrollTo(active, anchor: .center)
                        }
                    }
                }
                .onChange(of: active, initial: true) { _, index in
                    if Date() > manualUntil, !lines.isEmpty {
                        withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.32)) {
                            proxy.scrollTo(index ?? 0, anchor: index == nil ? .top : .center)
                        }
                    }
                }
            }.mask(LinearGradient(stops: [.init(color: .clear, location: 0),
                .init(color: .black, location: 0.1), .init(color: .black, location: 0.88),
                .init(color: .clear, location: 1)], startPoint: .top, endPoint: .bottom))
                .task(id: edition.id + "/" + String(edition.seconds) + "/" + refresh.uuidString) {
                    lines = []; offset = 0; status = ""; manualUntil = .distantPast
                    guard let track = player.track else { return }
                    offset = UserDefaults.standard.double(forKey: "lyricDelay." + track.id)
                    let force = reloadID == track.id
                    reloadID = nil
                    lines = edition.read()
                    if !force && Lyric.timed(lines) { return }
                    guard !track.local || localConsent == track.id else { return }
                    status = "Ищем текст…"
                    do {
                        let found = try await edition.fetch(track, replace: force)
                        try Task.checkCancellation()
                        if !found.isEmpty { lines = found }
                        status = lines.isEmpty ? "Текст не найден" : ""
                    } catch {
                        if !Task.isCancelled { status = lines.isEmpty ? "Текст недоступен. " + error.localizedDescription : "" }
                    }
                }
        }
        .sheet(item: $editing) { song in
            NavigationStack {
                VStack(alignment: .leading) {
                    Text("Добавь минимум две строки вида [00:12.50] Текст").font(.footnote)
                    TextEditor(text: $draft)
                }.padding().navigationTitle("Текст песни").navigationBarTitleDisplayMode(.inline)
                    .toolbar {
                        Button("Сохранить") {
                            let parsed = Lyric.parse(draft, synced: true)
                            do {
                                try LyricEdition(song, duration: player.duration).savePersonal(parsed)
                                if song.id == player.track?.id {
                                    delay(0); reloadID = nil; refresh = UUID()
                                }
                            } catch { status = error.localizedDescription }
                            editing = nil
                        }.disabled(!Lyric.timed(Lyric.parse(draft, synced: true)))
                    }
            }
        }
    }
}

struct LyricPreview: View {
    @EnvironmentObject var player: Player
    let song: Track
    @ObservedObject var clock: PlaybackTime
    let open: () -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @ViewState private var lines: [Lyric] = []
    @ViewState private var offset = 0.0
    var body: some View {
        let edition = LyricEdition(song, duration: player.duration)
        let current = Lyric.active(lines, at: clock.seconds + Lyric.displayLead, offset: offset) ?? -1
        Button(action: open) {
            VStack(spacing: 3) {
                if lines.indices.contains(current) {
                    Text(lines[current].text).font(.subheadline.bold())
                    if lines.indices.contains(current+1) {
                        Text(lines[current+1].text).font(.caption).opacity(0.65)
                    }
                } else { Label("Текст песни", systemImage: "quote.bubble").font(.footnote) }
            }.lineLimit(2).frame(maxWidth: .infinity, minHeight: 58).windowMaterial(18)
        }.animation(reduceMotion ? nil : .easeInOut(duration: 0.22), value: current)
        .task(id: edition) {
            offset = UserDefaults.standard.double(forKey: "lyricDelay." + song.id)
            lines = edition.read()
            if !song.local && !Lyric.timed(lines) {
                do {
                    try await Task.sleep(for: .milliseconds(500))
                    let found = try await edition.fetch(song)
                    try Task.checkCancellation()
                    if !found.isEmpty { lines = found }
                } catch { }
            }
        }
    }
}
