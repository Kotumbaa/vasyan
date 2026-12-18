import SwiftUI

struct Library: View {
    @EnvironmentObject var player: Player
    @EnvironmentObject var account: Account
    @EnvironmentObject var lan: Connect
    @EnvironmentObject var offline: Offline
    @Environment(\.scenePhase) var phase
    @ViewState private var profile = false
    @ViewState private var expanded = false
    private var active: Bool { player.track != nil || lan.remoteSong != nil }
    private var problem: String? { account.problem ?? offline.message ?? player.waveProblem }

    private var controls: some View {
        HStack(spacing: 2) {
            NavigationLink { Devices() } label: {
                Image(systemName: lan.peer == nil ? "laptopcomputer.and.iphone" : "speaker.wave.2.fill")
                    .font(.system(size: 18, weight: .medium))
                    .foregroundStyle(lan.peer == nil ? Color.primary : accent)
                    .frame(width: 44, height: 44)
                    .overlay(alignment: .bottom) {
                        if lan.peer != nil { Circle().fill(accent).frame(width: 4, height: 4).padding(.bottom, 4) }
                    }.contentShape(Rectangle())
            }.accessibilityLabel(lan.peer.map { "Устройства, подключено \($0)" } ?? "Устройства")
            Button { profile = true } label: {
                ProfileBadge(user: account.session?.user).frame(width: 44, height: 44).contentShape(Rectangle())
            }.accessibilityLabel("Аккаунт и настройки")
        }.buttonStyle(.plain)
    }

    private func page<V: View>(_ view: V) -> some View {
        NavigationStack {
            view.toolbar {
                if V.self == Home.self {
                    if #available(iOS 26, *) {
                        ToolbarItem(placement: .topBarLeading) { Wordmark() }
                            .sharedBackgroundVisibility(.hidden)
                    } else {
                        ToolbarItem(placement: .topBarLeading) { Wordmark() }
                    }
                }
                ToolbarItem(placement: .topBarTrailing) {
                    if #available(iOS 26, *) { controls }
                    else { controls.background(.regularMaterial, in: Capsule()) }
                }
            }
        }
    }

    private func legacy<V: View>(_ view: V) -> some View {
        page(view).safeAreaInset(edge: .bottom, spacing: 0) {
            if active {
                MiniPlayer { expanded = true }.padding(8)
                    .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 18))
                    .padding(.horizontal, 10)
            }
        }
    }

    @ViewBuilder private var tabs: some View {
        if #available(iOS 26.1, *) {
            TabView {
                Tab("Главная", systemImage: "house.fill") { page(Home()) }
                Tab("Медиатека", systemImage: "square.stack.fill") { page(Shelf()) }
                Tab(role: .search) { page(Search()) }
            }
            .tabBarMinimizeBehavior(.onScrollDown)
            .tabViewBottomAccessory(isEnabled: active) {
                DockPlayer { expanded = true }
            }
        } else {
            TabView {
                legacy(Home()).tabItem { Label("Главная", systemImage: "house.fill") }
                legacy(Shelf()).tabItem { Label("Медиатека", systemImage: "square.stack.fill") }
                legacy(Search()).tabItem { Label("Поиск", systemImage: "magnifyingglass") }
            }
        }
    }

    var body: some View {
        tabs.id(account.uid)
        .background { if active { PlaybackKeys(expanded: $expanded) } }
        .sheet(isPresented: $profile) { AccountPage() }
        .sheet(isPresented: $expanded) {
            if let song = lan.remoteSong { RemoteListening(song: song).preferredColorScheme(.dark) }
            else { NowPlaying(clock: player.time).preferredColorScheme(.dark) }
        }
        .onChange(of: active) { if !active { expanded = false } }
        .task(id: account.uid) {
            lan.disconnect()
            player.attach(account)
            Offline.shared.account = account
            player.lan = lan
            await account.reload()
        }
        .onChange(of: phase) { if phase != .active { player.save() } }
        .task(id: phase) {
            guard phase == .active, account.discoveryLoaded else { return }
            await account.refreshDiscovery()
        }
        .alert("Vasyan", isPresented: Binding(get: { problem != nil && !expanded }, set: { shown in
            if !shown { account.problem = nil; offline.message = nil; player.waveProblem = nil }
        })) { Button("Понятно") {} } message: { Text(problem ?? "") }
    }
}

struct SignInPrompt: View {
    @ViewState private var show = false
    var body: some View {
        Button("Войти в Vasyan", systemImage: "person.circle") { show = true }
            .sheet(isPresented: $show) { AccountPage() }
    }
}

struct ProfileBadge: View {
    let user: Session.User?
    var body: some View {
        if let user {
            let name = user.displayName ?? user.username ?? "V"
            let letters = name.split(separator: " ").prefix(2).compactMap(\.first)
            Text(letters.isEmpty ? "V" : String(letters).uppercased())
                .font(.system(size: 12, weight: .bold, design: .rounded)).foregroundStyle(ink)
                .lineLimit(1).minimumScaleFactor(0.65).frame(width: 30, height: 30)
                .background(LinearGradient(colors: [mint, Color(red: 0.62, green: 0.76, blue: 1)],
                                           startPoint: .topLeading, endPoint: .bottomTrailing), in: Circle())
        } else {
            Image(systemName: "person.crop.circle").font(.system(size: 26, weight: .medium))
                .foregroundStyle(.primary)
        }
    }
}

struct Wordmark: View {
    var body: some View {
        HStack(spacing: 8) {
            HStack(spacing: 2) {
                ForEach(0..<5) { bar in
                    Capsule().frame(width: 4, height: [18,25,13,20,28][bar])
                        .offset(y: [-3,1,7,2,-1][bar])
                }
            }.foregroundStyle(LinearGradient(colors: [accent, Color(red: 0.41, green: 0.55, blue: 0.98)],
                                             startPoint: .topLeading, endPoint: .bottomTrailing))
            Text("vasyan").font(.system(size: 28, weight: .heavy, design: .rounded))
                .tracking(-1.3).foregroundStyle(.primary)
        }.fixedSize().accessibilityElement(children: .ignore)
            .accessibilityLabel("Vasyan").accessibilityAddTraits(.isHeader)
    }
}

struct WaveArt: View {
    var phase = 0.0
    var body: some View {
        Canvas { ctx, size in
            for line in 0..<39 {
                let t = Double(line) / 38
                var path = Path()
                for step in 0...120 {
                    let x = Double(step)/120
                    let y = 0.71 + t*0.28 - x*0.37 + sin(6*x + t*3.1 + phase) * (0.09 + x*0.2)
                    let point = CGPoint(x: x*size.width, y: y*size.height)
                    if step == 0 { path.move(to: point) } else { path.addLine(to: point) }
                }
                ctx.stroke(path, with: .color(mint.opacity(0.18 + 0.52*t)), lineWidth: 1)
            }
        }
        .background(LinearGradient(colors: [Color(red:0.07,green:0.11,blue:0.21), Color(red:0.19,green:0.24,blue:0.46),
                                             Color(red:0.13,green:0.55,blue:0.56)],
                                   startPoint: .topLeading, endPoint: .bottomTrailing))
        .accessibilityHidden(true)
    }
}

struct Home: View {
    @EnvironmentObject var account: Account
    @EnvironmentObject var player: Player
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @AppStorage("wave.mood") private var mood = Mood.all
    @ViewState private var songs: [Track] = []
    @ViewState private var issue: String?
    @ViewState private var waiting = false
    @ViewState private var login = false

    private var caption: String {
        if account.uid == nil { return "Войди, чтобы слушать свою подборку" }
        if !account.discoveryLoaded || account.busy { return "Загружаем твою музыку…" }
        if account.taste.familiar.isEmpty, let issue = account.discoveryIssue { return issue }
        return account.taste.caption
    }

    private var recent: [Track] {
        var seen = Set<String>()
        let history = account.listening.filter { $0.skipped != true }.map(\.track)
        return Array(([player.playing ? player.track : nil].compactMap { $0 } + history + player.recent)
            .filter { seen.insert($0.id).inserted }.prefix(18))
    }

    private func reload(force: Bool = false) async {
        issue = nil
        async let popular = Worker.live.popular()
        if account.uid != nil {
            if force { await account.reload() }
            await account.refreshDiscovery(force: force)
        }
        do { songs = try await popular }
        catch { if !Task.isCancelled { issue = "Популярное сейчас недоступно." } }
    }

    private func start() {
        guard account.uid != nil else { login = true; return }
        if player.mood == mood { player.toggle(); return }
        waiting = true
        Task {
            defer { waiting = false }
            do {
                let tracks = try await account.wave(mood, excluding: [])
                guard !tracks.isEmpty else { account.problem = "Нет рекомендаций. Попробуй другое настроение."; return }
                player.start(tracks, wave: mood)
            } catch { account.problem = error.localizedDescription }
        }
    }

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 16) {
                VStack(alignment: .leading, spacing: 10) {
                    Text("Моя волна").font(.system(.largeTitle, design: .rounded, weight: .bold)).tracking(-0.8)
                    Text(caption)
                        .font(.subheadline)
                    Spacer(minLength: 36)
                    HStack {
                        Menu {
                            Picker("Настроение", selection: $mood) {
                                ForEach(Mood.allCases, id: \.self) { Text($0.label).tag($0) }
                            }
                        } label: {
                            Label(mood.label, systemImage: "sparkles").font(.subheadline.weight(.semibold)).foregroundStyle(.white)
                                .padding(.horizontal, 16).frame(minHeight: 44).background(.thinMaterial, in: Capsule()).environment(\.colorScheme, .dark)
                        }
                        Spacer()
                        Button(action: start) {
                            Group {
                                if waiting { ProgressView().tint(ink) }
                                else {
                                    Image(systemName: player.mood == mood && (player.playing || player.loading) ? "pause.fill" : "play.fill")
                                        .font(.title2).foregroundStyle(ink)
                                }
                            }.frame(width: 56, height: 56).background(.white, in: Circle())
                        }.accessibilityLabel(player.mood == mood && player.playing ? "Пауза" : "Запустить волну")
                    }.disabled(waiting || (account.uid != nil && !account.discoveryLoaded))
                }.padding(22).foregroundStyle(.white).tint(mint).background {
                    if player.mood == mood && player.playing && !reduceMotion {
                        TimelineView(.animation(minimumInterval: 1.0 / 20)) { context in
                            WaveArt(phase: context.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 9) * 2 * .pi / 9)
                        }
                    } else { WaveArt() }
                }.clipShape(RoundedRectangle(cornerRadius: 30)).padding(.bottom, 8)
                CoverRail(name: "Недавно играло", songs: recent)
                if let warning = account.discoveryIssue { Text(warning).font(.footnote).foregroundStyle(.secondary) }
                if !account.mixes.isEmpty && !account.taste.familiar.isEmpty {
                    Text("Миксы дня").font(.title2.bold())
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(alignment: .top, spacing: 14) {
                            ForEach(account.mixes) { mix in
                                NavigationLink { SongPage(title: mix.label, songs: mix.tracks ?? []) } label: {
                                    VStack(alignment: .leading) {
                                        Poster(item: mix, size: 144)
                                        Text(mix.label).font(.headline).lineLimit(2)
                                    }.frame(width: 144)
                                }.buttonStyle(.plain)
                            }
                        }
                    }
                }
                CoverRail(name: "Любимые треки", songs: account.favorites)
                if let issue { Text(issue).foregroundStyle(.secondary) }
                NavigationLink { SongPage(title: "Популярное", songs: songs) } label: {
                    HStack(spacing: 8) {
                        Text("Популярное").font(.title2.bold())
                        Image(systemName: "chevron.right").font(.footnote.bold()).foregroundStyle(.secondary)
                    }
                }.buttonStyle(.plain).padding(.top, 6)
                if songs.isEmpty && issue == nil { ProgressView() }
                SongRows(songs: songs, limit: 6)
            }.padding(18)
        }.background(canvas).navigationTitle("").navigationBarTitleDisplayMode(.inline)
            .sheet(isPresented: $login) { AccountPage() }
            .task { if songs.isEmpty || (account.uid != nil && !account.discoveryLoaded) { await reload() } }.refreshable { await reload(force: true) }
    }
}

struct Search: View {
    @EnvironmentObject var player: Player
    @EnvironmentObject var account: Account
    @EnvironmentObject var offline: Offline
    @ViewState private var input = ""
    @ViewState private var kind = Kind.all
    @ViewState private var mixed: [SearchHit] = []
    private func sectionLink(_ category: Kind) -> some View {
        Button { kind = category } label: {
            HStack(spacing: 7) {
                Text(category.label).font(.title3.bold())
                Image(systemName: "chevron.right").font(.caption.bold()).foregroundStyle(.secondary)
            }
        }.buttonStyle(.plain).padding(.top, 8)
    }
    @AppStorage("catalog.source") private var source = CatalogSource.initial
    @ViewState private var preview: [Track] = []
    @ViewState private var previewQuery = ""
    private var query: String { input.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var permalink: Bool { SoundCloud.path(query) != nil }
    private var saved: [Track] {
        guard !query.isEmpty, !query.contains("://") else { return [] }
        let words = query.split(whereSeparator: { $0.isWhitespace })
        var seen = Set<String>()
        return (offline.items.map(\.track) + account.favorites + account.listening.map(\.track)).filter { song in
            seen.insert(song.id).inserted && words.allSatisfy {
                (song.title + " " + song.artist).localizedStandardContains(String($0))
            }
        }
    }
    @ViewState private var songs: [Track] = []
    @ViewState private var groups: [CollectionItem] = []
    @ViewState private var status = ""
    @ViewState private var retry = 0
    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 14) {
                Picker("Источник", selection: $source) {
                    ForEach(CatalogSource.allCases, id: \.self) { Text($0.rawValue).tag($0) }
                }.pickerStyle(.segmented).disabled(permalink)
                    .onChange(of: source) { kind = source == .soundCloud ? .track : .all }
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack {
                        ForEach(source == .soundCloud || permalink ? [Kind.track] : Kind.allCases, id: \.self) { k in
                            Button(k.label) { kind = k }.font(.subheadline.bold()).padding(10)
                                .foregroundStyle(kind == k ? canvas : Color.primary)
                                .background(kind == k ? accent : Color.primary.opacity(0.08), in: Capsule())
                        }
                    }
                }
                if input.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    NavigationLink { ImportPage() } label: {
                        Label("Импортировать плейлист", systemImage: "square.and.arrow.down")
                    }.padding(.vertical, 8)
                    if !player.recent.isEmpty {
                        Text("Недавно играло").font(.title2.bold())
                        SongRows(songs: player.recent, limit: 8)
                    } else {
                        CoverRail(name: "Любимые треки", songs: account.favorites)
                        CoverRail(name: "На iPhone", songs: offline.items.map(\.track))
                    }
                } else if let id = PlaylistLink.id(input) {
                    NavigationLink("Открыть плейлист") { Detail(id: id, kind: .playlist) }
                } else {
                    if (kind == .track || kind == .all) && !saved.isEmpty {
                        Text("В медиатеке и истории").font(.title3.bold())
                        SongRows(songs: saved, limit: 5)
                    }
                    if !status.isEmpty { Text(status).foregroundStyle(.secondary) }
                    if permalink || source == .soundCloud {
                        SongRows(songs: songs)
                    } else if kind == .all {
                        if !songs.isEmpty {
                            sectionLink(.track)
                            SongRows(songs: songs, limit: 5)
                        }
                        ForEach([Kind.artist, .album, .playlist], id: \.self) { category in
                            let list = mixed.filter { $0.kind == category }.compactMap(\.item)
                            if !list.isEmpty {
                                sectionLink(category)
                                GroupRows(items: Array(list.prefix(3)), kind: category)
                            }
                        }
                    } else {
                        SongRows(songs: songs)
                        GroupRows(items: groups, kind: kind)
                    }
                }
            }.padding(16)
        }.scrollDismissesKeyboard(.immediately).background(canvas).navigationTitle("Поиск")
            .searchable(text: $input, placement: .navigationBarDrawer(displayMode: .always),
                        prompt: "Песня, артист или ссылка")
            .autocorrectionDisabled().onSubmit(of: .search) { retry += 1 }
            .task(id: "\(kind.rawValue)/\(source.rawValue)/\(retry)/\(input)") {
                songs = []; groups = []; mixed = []
                let q = input.trimmingCharacters(in: .whitespacesAndNewlines)
                guard !q.isEmpty, PlaylistLink.id(q) == nil else { status = ""; return }
                guard !q.contains("://") || permalink else { status = "Вставь ссылку на трек SoundCloud или плейлист Spotify или YouTube."; return }
                status = "Ищем…"
                do {
                    try await Task.sleep(for: .milliseconds(380))
                    let category: Kind = source == .soundCloud || permalink ? .track : kind
                    let result = try await Worker.live.results(q, kind: category, source: source)
                    try Task.checkCancellation()
                    let key = source.rawValue + "/" + q
                    if category == .all { preview = result.songs; previewQuery = key }
                    songs = category == .track && previewQuery == key
                        ? CatalogResults.merge([result.songs, preview], query: q) : result.songs
                    mixed = result.hits
                    groups = mixed.compactMap(\.item)
                    status = groups.isEmpty && songs.isEmpty && saved.isEmpty ? "Ничего не найдено" : ""
                    if !result.unavailable.isEmpty { status = "Нет ответа от " + result.unavailable.joined(separator: ", ") }
                } catch { if !Task.isCancelled { status = error.localizedDescription } }
            }
    }
}

struct PlaybackKeys: View {
    @Binding var expanded: Bool
    @EnvironmentObject var player: Player
    @EnvironmentObject var lan: Connect
    @EnvironmentObject var account: Account
    @ViewState private var previous = 1.0
    private func change(_ delta: Double?) {
        let remote = lan.remoteSong != nil
        let level = remote ? lan.remote?.volume ?? 1 : player.level
        let next = delta.map { min(1, max(0, level + $0)) } ?? (level > 0 ? 0 : previous)
        if delta == nil && level > 0 { previous = level }
        if remote { lan.command("setVolume", volume: next) } else { player.volume(next) }
    }
    private func seek(_ delta: Double) {
        if lan.remoteSong != nil {
            lan.command("seek", seconds: max(0, (lan.remote?.positionMs ?? 0)/1000 + delta))
        } else { player.seek(player.time.seconds + delta) }
    }
    var body: some View {
        Group {
            Button("Пауза") { if lan.remoteSong != nil { lan.command("toggle") } else { player.toggle() } }
                .keyboardShortcut(.space, modifiers: .control)
            Button("Следующий") { if lan.remoteSong != nil { lan.command("next") } else { player.next() } }
                .keyboardShortcut(.rightArrow, modifiers: .command)
            Button("Предыдущий") { if lan.remoteSong != nil { lan.command("prev") } else { player.previous() } }
                .keyboardShortcut(.leftArrow, modifiers: .command)
            Button("Вперёд") { seek(10) }.keyboardShortcut(.rightArrow, modifiers: .option)
            Button("Назад") { seek(-10) }.keyboardShortcut(.leftArrow, modifiers: .option)
            Button("Громче") { change(0.1) }.keyboardShortcut(.upArrow, modifiers: .command)
            Button("Тише") { change(-0.1) }.keyboardShortcut(.downArrow, modifiers: .command)
            Button("Звук") { change(nil) }.keyboardShortcut("m")
            Button("Плеер") { expanded.toggle() }.keyboardShortcut("f")
            Button("В избранное") {
                if let song = lan.remoteSong ?? player.track, !song.local, account.uid != nil {
                    Task { await account.toggle(song) }
                }
            }.keyboardShortcut("l")
        }.frame(width: 0, height: 0).clipped().accessibilityHidden(true)
    }
}
