import SwiftUI
import AVKit

struct PrivacySettings: View {
    let uid: String
    @EnvironmentObject var account: Account
    @AppStorage private var history: Bool
    struct Profile: Decodable {
        let isPublic, showHistory, showActivity, showLikedTracks, participateLeaderboards: Bool
    }
    @ViewState private var profile: Profile?
    @ViewState private var saving = false
    @ViewState private var issue: String?
    init(uid: String) {
        self.uid = uid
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
    }
}

struct ShuffleButton: View {
    @EnvironmentObject var player: Player
    var body: some View {
        Button(action: player.shuffle) { Image(systemName: "shuffle").font(.body.bold()) }
            .tint(player.playlist.shuffled ? mint : .gray).accessibilityLabel("Перемешать")
    }
}

struct RepeatButton: View {
    @EnvironmentObject var player: Player
    var body: some View {
        Button(action: player.cycle) {
            Image(systemName: player.playlist.repeatMode == .one ? "repeat.1" : "repeat").font(.body.bold())
        }.tint(player.playlist.repeatMode == .off ? .gray : mint).accessibilityLabel("Повтор")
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
    @ViewState private var lyrics = false
    var body: some View {
        HStack {
            Routes().frame(width: 40, height: 44)
            Spacer()
            if let song = player.track, !song.local {
                Button { lyrics = true } label: { Image(systemName: "quote.bubble") }.accessibilityLabel("Текст")
                Spacer()
                if account.uid != nil {
                    Button { Task { await account.toggle(song) } } label: {
                        Image(systemName: account.contains(song) ? "heart.fill" : "heart")
                    }.disabled(account.busy).accessibilityLabel("Избранное")
                    Spacer()
                }
            }
            Menu {
                Menu("Скорость · \(player.rate.formatted())×") {
                    ForEach([Float(0.75), 1, 1.25, 1.5, 2], id: \.self) { speed in
                        Button("\(speed.formatted())×") { player.speed(speed) }
                    }
                }
                Menu("Таймер сна") {
                    ForEach([15, 30, 45, 60], id: \.self) { m in Button("\(m) мин") { player.sleep(minutes: m) } }
                    Button("Выключить") { player.sleep(minutes: 0) }
                }
            } label: { Image(systemName: player.sleepEnd == nil ? "slider.horizontal.3" : "moon.fill") }
            Spacer()
            Button { queue = true } label: { Image(systemName: "list.bullet") }.accessibilityLabel("Очередь")
        }.font(.title3).padding(.horizontal, 8)
            .sheet(isPresented: $queue) { UpNext() }
            .sheet(isPresented: $lyrics) { LyricsPage(clock: player.time) }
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

struct LyricsPage: View {
    @ObservedObject var clock: PlaybackTime
    @EnvironmentObject var player: Player
    @Environment(\.dismiss) var dismiss
    @ViewState private var lines: [Lyric] = []
    @ViewState private var status = ""
    private var active: Int? {
        lines.lastIndex { ($0.time ?? .infinity) <= clock.seconds }
    }
    var body: some View {
        NavigationStack {
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 22) {
                        if !status.isEmpty { Text(status) }
                        let current = active
                        ForEach(Array(lines.enumerated()), id: \.offset) { i, line in
                            Text(line.text).font(.system(.title2, design: .rounded, weight: .bold))
                                .foregroundStyle(line.time == nil ? .white : current == i ? mint : Color.white.opacity(0.52))
                                .onTapGesture { if let t = line.time { player.seek(t) } }.id(i)
                        }
                    }.padding(24).padding(.bottom, 160)
                }.onChange(of: active) { _, index in
                    if let index { withAnimation { proxy.scrollTo(index, anchor: .center) } }
                }
            }.background(LinearGradient(colors: [.indigo.opacity(0.54), ink], startPoint: .topLeading, endPoint: .bottom))
                .navigationTitle(player.track?.title ?? "Текст").navigationBarTitleDisplayMode(.inline)
                .toolbar { Button("Готово") { dismiss() } }
                .task(id: player.track?.id) {
                    lines = []
                    guard let track = player.track, !track.local else { status = "Для локального файла текста нет"; return }
                    status = "Ищем текст…"
                    do {
                        let found = try await Worker.live.lyrics(track)
                        try Task.checkCancellation()
                        lines = found; status = found.isEmpty ? "Текст не найден" : ""
                    } catch { if !Task.isCancelled { status = "Текст недоступен. " + error.localizedDescription } }
                }
        }
    }
}
