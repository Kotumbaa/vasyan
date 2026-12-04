import SwiftUI
import AVKit

struct PrivacySettings: View {
    let uid: String
    @EnvironmentObject var account: Account
    @AppStorage private var history: Bool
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
        _history = AppStorage(wrappedValue: false, "history." + uid)
    }
    private func update(_ value: [String: Bool]? = nil) async {
        saving = true
        defer { saving = false }
        do {
            profile = try await account.authorized { token in
                let body = try value.map { try JSONEncoder().encode($0) }
                let data = try await Worker.live.call(value == nil ? "me" : "users/me",
                    method: value == nil ? "GET" : "PATCH", body: body, token: token)
                return try JSONDecoder().decode(Profile.self, from: data)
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
                flag("История", "showHistory", profile.showHistory)
                flag("Любимые треки", "showLikedTracks", profile.showLikedTracks)
                flag("Участие в рейтингах", "participateLeaderboards", profile.participateLeaderboards)
            }
        }
        Section {
            Toggle("Отправлять историю с iPhone", isOn: $history)
            if account.historyFailed { Text("Часть прослушиваний не удалось отправить.") }
            if let issue { Text(issue).foregroundStyle(.orange) }
        } footer: {
            Text("История передаёт треки, время прослушивания и пропуски в Vasyan для рекомендаций. Импорт из Файлов исключён.")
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
    @EnvironmentObject var player: Player
    @EnvironmentObject var account: Account
    @EnvironmentObject var offline: Offline
    @ViewState private var queue = false
    @ViewState private var sound = false
    @Binding var lyrics: Bool
    var body: some View {
        HStack(spacing: 0) {
            Routes().frame(width: 40, height: 44)
            Spacer(minLength: 0)
            if player.track != nil {
                Button { withAnimation(.easeInOut(duration: 0.22)) { lyrics.toggle() } } label: {
                    Image(systemName: lyrics ? "quote.bubble.fill" : "quote.bubble")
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
        }.font(.system(size: 19, weight: .medium)).padding(.horizontal, 8).padding(.vertical, 3)
            .background(.ultraThinMaterial, in: Capsule())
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
                        Button { player.jump(i) } label: {
                            HStack {
                                Artwork(track: song).frame(width: 42)
                                VStack(alignment: .leading) {
                                    Text(song.title).font(.subheadline.bold())
                                    Text(song.artist).font(.caption).foregroundStyle(.secondary)
                                }.lineLimit(1)
                                Spacer()
                                if i == player.index { Image(systemName: "waveform") }
                            }.foregroundStyle(i == player.index ? mint : .white)
                        }.deleteDisabled(i == player.index).id(i)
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
    private var active: Int? {
        lines.lastIndex { ($0.time ?? .infinity) <= clock.seconds - offset }
    }
    var body: some View {
        VStack {
            HStack {
                Menu("Текст · LRCLIB") {
                    Button("Найти заново") {
                        reloadID = player.track?.id; refresh = UUID()
                    }
                    Button("Раньше на 0,5 с") { offset -= 0.5 }
                    Button("Позже на 0,5 с") { offset += 0.5 }
                    Button("Сбросить сдвиг") { offset = 0 }
                }
                if offset != 0 { Text("\(offset, specifier: "%+.1f") с") }
            }.font(.footnote)
            if let song = player.track, song.local, localConsent != song.id, lines.isEmpty {
                Button("Передать название и артиста в Vasyan для поиска текста") {
                    localConsent = song.id; refresh = UUID()
                }.font(.footnote)
            }
            ScrollViewReader { proxy in
                ScrollView(showsIndicators: false) {
                    LazyVStack(alignment: .leading, spacing: 22) {
                        if !status.isEmpty { Text(status) }
                        let current = active
                        ForEach(Array(lines.enumerated()), id: \.offset) { i, line in
                            Text(line.text).font(.system(.title2, design: .rounded, weight: .bold))
                                .foregroundStyle(line.time == nil ? .white : current == i ? .white : Color.white.opacity(0.5))
                                .onTapGesture { if let t = line.time { manualUntil = .distantPast; player.seek(t + offset) } }.id(i)
                        }
                    }.padding(.vertical, 70).frame(maxWidth: .infinity, alignment: .leading)
                }.simultaneousGesture(DragGesture().onChanged { _ in manualUntil = Date().addingTimeInterval(3.5) })
                .onChange(of: active) { _, index in
                    if let index, Date() > manualUntil {
                        withAnimation(reduceMotion ? nil : .easeInOut) { proxy.scrollTo(index, anchor: .center) }
                    }
                }
            }.mask(LinearGradient(stops: [.init(color: .clear, location: 0),
                .init(color: .black, location: 0.1), .init(color: .black, location: 0.88),
                .init(color: .clear, location: 1)], startPoint: .top, endPoint: .bottom))
                .task(id: (player.track?.id ?? "") + refresh.uuidString) {
                    lines = []; offset = 0; status = ""; manualUntil = .distantPast
                    guard let track = player.track else { return }
                    let cache = URL.cachesDirectory.appendingPathComponent("lyrics-" + AudioCache.key(track.id))
                    if reloadID != track.id, let data = try? Data(contentsOf: cache),
                       let saved = try? JSONDecoder().decode([Lyric].self, from: data) {
                        lines = saved; return
                    }
                    reloadID = nil
                    guard !track.local || localConsent == track.id else { return }
                    status = "Ищем текст…"
                    do {
                        let found = try await Worker.live.lyrics(track)
                        try Task.checkCancellation()
                        if !found.isEmpty { try? JSONEncoder().encode(found).write(to: cache, options: .atomic) }
                        lines = found; status = found.isEmpty ? "Текст не найден" : ""
                    } catch { if !Task.isCancelled { status = "Текст недоступен. " + error.localizedDescription } }
                }
        }
    }
}

struct LyricPreview: View {
    let song: Track
    @ObservedObject var clock: PlaybackTime
    let open: () -> Void
    @ViewState private var lines: [Lyric] = []
    var body: some View {
        let current = lines.lastIndex { ($0.time ?? .infinity) <= clock.seconds } ?? 0
        Button(action: open) {
            VStack(spacing: 3) {
                if lines.indices.contains(current) {
                    Text(lines[current].text).font(.subheadline.bold())
                    if lines.indices.contains(current+1) {
                        Text(lines[current+1].text).font(.caption).opacity(0.65)
                    }
                } else { Label("Текст песни", systemImage: "quote.bubble").font(.footnote) }
            }.lineLimit(2).frame(maxWidth: .infinity, minHeight: 58)
        }.task(id: song.id) {
            lines = []
            let url = URL.cachesDirectory.appendingPathComponent("lyrics-" + AudioCache.key(song.id))
            if let data = try? Data(contentsOf: url), let saved = try? JSONDecoder().decode([Lyric].self, from: data) {
                lines = saved
            } else if !song.local {
                do {
                    try await Task.sleep(for: .milliseconds(500))
                    let found = try await Worker.live.lyrics(song)
                    try Task.checkCancellation()
                    lines = found
                    if !found.isEmpty { try? JSONEncoder().encode(found).write(to: url, options: .atomic) }
                } catch { }
            }
        }
    }
}
