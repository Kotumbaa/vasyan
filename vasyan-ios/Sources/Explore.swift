import SwiftUI

struct Library: View {
    @EnvironmentObject var player: Player
    @EnvironmentObject var account: Account
    @EnvironmentObject var lan: Connect
    @EnvironmentObject var offline: Offline
    @Environment(\.scenePhase) var phase
    @ViewState private var profile = false
    @ViewState private var expanded = false
    @State private var tab = 0
    @State private var navigationID = UUID()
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
                    .windowMaterial(18)
                    .padding(.horizontal, 10)
            }
        }
    }

    @ViewBuilder private var tabs: some View {
        if #available(iOS 26.1, *) {
            TabView(selection: $tab) {
                Tab("Главная", systemImage: "house.fill", value: 0) { page(Home()) }
                Tab("Медиатека", systemImage: "square.stack.fill", value: 1) { page(Shelf()) }
                Tab(value: 2, role: .search) { page(Search()) }
            }
            .tabBarMinimizeBehavior(.onScrollDown)
            .tabViewBottomAccessory(isEnabled: active) {
                DockPlayer { expanded = true }
            }
        } else {
            TabView(selection: $tab) {
                legacy(Home()).tag(0).tabItem { Label("Главная", systemImage: "house.fill") }
                legacy(Shelf()).tag(1).tabItem { Label("Медиатека", systemImage: "square.stack.fill") }
                legacy(Search()).tag(2).tabItem { Label("Поиск", systemImage: "magnifyingglass") }
            }
        }
    }

    var body: some View {
        tabs.id(navigationID).id(account.uid)
        .onOpenURL { url in
            guard url.scheme == "vasyan", let route = url.host,
                  ["home", "library", "search", "player"].contains(route) else { return }
            profile = false
            expanded = route == "player" && active
            if !expanded {
                tab = route == "search" ? 2 : route == "library" ? 1 : 0
                navigationID = UUID()
            }
        }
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
            #if LAN_DIAGNOSTICS
            Task { await Nearby.checkIfRequested(uid: account.uid) }
            #endif
            account.flushHistory()
            await account.reload()
        }
        .onChange(of: phase) { if phase != .active { player.save() } }
        .task(id: phase) {
            guard phase == .active, account.uid != nil else { return }
            account.listVersion += 1
            account.flushHistory()
            async let favorites: Void = account.syncFavorites()
            if account.discoveryLoaded { await account.refreshDiscovery() }
            await favorites
        }
        .alert("Vasyan", isPresented: Binding(get: { problem != nil && !expanded }, set: { shown in
            if !shown { account.problem = nil; offline.message = nil; player.waveProblem = nil }
        })) { Button("Понятно") {} } message: { Text(problem ?? "") }
    }
}

struct SignInPrompt: View {
    @ViewState private var show = false
    var body: some View {
        Button("Войти в vasyan", systemImage: "person.circle") { show = true }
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
                .background(Color(white: 0.89), in: Circle())
        } else {
            Image(systemName: "person.crop.circle").font(.system(size: 26, weight: .medium))
                .foregroundStyle(.primary)
        }
    }
}

struct Wordmark: View {
    var body: some View {
        HStack(spacing: 8) {
            Image("VasyanMark").resizable().scaledToFit().frame(width: 32, height: 32)
                .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
            Text("vasyan").font(.system(size: 26, weight: .bold)).tracking(-1.1)
        }.fixedSize().accessibilityElement(children: .ignore)
            .accessibilityLabel("vasyan").accessibilityAddTraits(.isHeader)
    }
}

private struct WaveCard: View {
    let caption: String
    let playing: Bool
    let waiting: Bool
    let disabled: Bool
    @Binding var mood: Mood
    let start: () -> Void
    @Environment(\.accessibilityReduceMotion) private var still
    @Namespace private var highlight

    private var title: some View {
        Label("Моя волна", systemImage: "waveform")
            .font(.title2.bold()).tracking(-0.5).accessibilityAddTraits(.isHeader)
    }

    private var play: some View {
        Button(action: start) {
            HStack(spacing: 7) {
                if waiting { ProgressView().tint(canvas).controlSize(.small) }
                else { Image(systemName: playing ? "pause.fill" : "play.fill").font(.caption.bold()) }
                Text(playing ? "Пауза" : "Слушать").font(.subheadline.bold())
            }.padding(.horizontal, 16).frame(minHeight: 44)
                .foregroundStyle(canvas).background(accent, in: Capsule())
        }.buttonStyle(MusicPress()).disabled(disabled || waiting)
    }

    private var moods: some View {
        ScrollViewReader { proxy in
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 7) {
                    ForEach(Mood.allCases, id: \.self) { mode in
                        Button {
                            withAnimation(still ? nil : .spring(duration: 0.32)) {
                                mood = mode
                                proxy.scrollTo(mode, anchor: .center)
                            }
                        } label: {
                            Text(mode.label).font(.subheadline.weight(.semibold))
                                .fixedSize().padding(.horizontal, 14).frame(minHeight: 38)
                                .background {
                                    if mood == mode {
                                        Capsule().fill(.primary.opacity(0.17))
                                            .matchedGeometryEffect(id: "mood", in: highlight)
                                    }
                                }
                                .background(Color.primary.opacity(0.065), in: Capsule())
                                .frame(minHeight: 44).contentShape(Rectangle())
                        }.buttonStyle(MusicPress()).id(mode)
                            .accessibilityAddTraits(mood == mode ? .isSelected : [])
                    }
                }
            }.contentMargins(.horizontal, 18, for: .scrollContent)
                .onAppear { proxy.scrollTo(mood, anchor: .center) }
        }.disabled(waiting)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            ViewThatFits(in: .horizontal) {
                HStack { title.fixedSize(); Spacer(minLength: 10); play.fixedSize() }
                VStack(alignment: .leading) { title; play }
            }.padding(.horizontal, 18)
            Text(caption).font(.subheadline).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true).padding(.horizontal, 18)
            moods
        }
        .padding(.top, 18).padding(.bottom, 12)
        .windowMaterial(26)
        .animation(still ? nil : .spring(duration: 0.32), value: playing)
    }
}

private struct DailyMixes: View {
    let mixes: [CollectionItem]
    @EnvironmentObject private var player: Player
    @ScaledMetric private var size = 172.0

    var body: some View {
        Text("Ваши миксы").font(.title2.bold()).accessibilityAddTraits(.isHeader)
        ScrollView(.horizontal, showsIndicators: false) {
            LazyHStack(alignment: .top, spacing: 14) {
                ForEach(mixes) { mix in
                    let tracks = mix.tracks ?? []
                    let width = min(size, 218)
                    VStack(alignment: .leading, spacing: 5) {
                        NavigationLink { SongPage(title: mix.label, songs: tracks) } label: {
                            Poster(item: mix, size: width)
                        }.buttonStyle(MusicPress()).accessibilityLabel(mix.label)
                            .overlay(alignment: .bottomTrailing) {
                                if !tracks.isEmpty {
                                    Button { player.start(tracks) } label: {
                                        Image(systemName: "play.fill").font(.subheadline)
                                            .foregroundStyle(ink).frame(width: 36, height: 36)
                                            .background(.white, in: Circle()).frame(width: 44, height: 44)
                                    }.buttonStyle(MusicPress()).accessibilityLabel("Слушать \(mix.label)").padding(7)
                                }
                            }
                        Text(mix.label).font(.subheadline.bold()).lineLimit(2)
                        Text(tracks.prefix(3).map(\.artist).joined(separator: ", "))
                            .foregroundStyle(.secondary).font(.caption).lineLimit(2)
                    }.frame(width: width, alignment: .leading)
                }
            }.scrollTargetLayout()
        }.contentMargins(.horizontal, 18, for: .scrollContent)
            .scrollTargetBehavior(.viewAligned).padding(.horizontal, -18)
    }
}

struct Home: View {
    @EnvironmentObject var account: Account
    @EnvironmentObject var player: Player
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

    @Environment(\.scenePhase) private var scenePhase
    @ViewState private var chartRequest: UUID?
    @ViewState private var loadedChart = false

    @MainActor private func refreshChart() async {
        let request = UUID()
        chartRequest = request
        defer { if chartRequest == request { chartRequest = nil } }
        do {
            let latest = try await Worker.live.popular()
            guard chartRequest == request, !Task.isCancelled else { return }
            songs = latest
            loadedChart = true
            issue = nil
        } catch {
            guard chartRequest == request, !Task.isCancelled else { return }
            issue = "Не удалось обновить «Сейчас слушают»."
        }
    }

    private func refreshHome() async {
        async let chart: Void = refreshChart()
        if account.uid != nil {
            await account.reload()
            await account.refreshDiscovery(force: true)
        }
        await chart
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
                WaveCard(caption: caption,
                         playing: player.mood == mood && (player.playing || player.loading),
                         waiting: waiting, disabled: account.uid != nil && !account.discoveryLoaded,
                         mood: $mood, start: start)
                if let warning = account.discoveryIssue, warning != caption {
                    Text(warning).font(.footnote).foregroundStyle(.secondary)
                }
                if !account.mixes.isEmpty {
                    DailyMixes(mixes: account.mixes)
                }
                CoverRail(name: "Недавно играло", songs: recent)
                CoverRail(name: "Любимые треки", songs: account.favorites)
                if let issue { Text(issue).foregroundStyle(.secondary) }
                NavigationLink { SongPage(title: "Сейчас слушают", songs: songs) } label: {
                    HStack(spacing: 8) {
                        Text("Сейчас слушают").font(.title2.bold())
                        Image(systemName: "chevron.right").font(.footnote.bold()).foregroundStyle(.secondary)
                    }
                }.buttonStyle(.plain).padding(.top, 6)
                if songs.isEmpty && issue == nil {
                    if loadedChart { Text("За последние сутки пока нет прослушиваний.").foregroundStyle(.secondary) }
                    else { ProgressView() }
                }
                SongRows(songs: songs, limit: 6)
            }.padding(18)
        }.background { MusicBackdrop() }.navigationTitle("").navigationBarTitleDisplayMode(.inline)
            .sheet(isPresented: $login) { AccountPage() }
            .task {
                if account.uid != nil && !account.discoveryLoaded { await account.refreshDiscovery() }
            }
            .task(id: scenePhase) {
                guard scenePhase == .active else { return }
                await refreshChart()
                while !Task.isCancelled {
                    do { try await Task.sleep(for: .seconds(300)) } catch { return }
                    if chartRequest == nil { await refreshChart() }
                }
            }
            .refreshable { await refreshHome() }
    }
}

struct Search: View {
    @EnvironmentObject var player: Player
    @EnvironmentObject var account: Account
    @EnvironmentObject var offline: Offline
    @ViewState private var input = ""
    @ViewState private var history: [String] = []
    @ViewState private var clearHistory = false
    private var historyKey: String {
        "search.history." + (account.uid.map { AudioCache.key($0) } ?? "guest")
    }
    private func saveHistory(_ entries: [String]) {
        history = entries
        UserDefaults.standard.set(entries, forKey: historyKey)
    }
    private func rememberQuery() {
        let q = query
        guard !q.isEmpty, q.utf8.count <= 512, !q.contains("/"),
              !q.lowercased().hasPrefix("spotify:"), PlaylistLink.id(q) == nil else { return }
        let older = history.filter { $0.caseInsensitiveCompare(q) != .orderedSame }
        saveHistory([q] + older.prefix(11))
    }
    @ViewBuilder private var recentQueries: some View {
        if !history.isEmpty {
            HStack {
                Text("Недавние запросы").font(.title3.bold())
                Spacer()
                Button("Очистить") { clearHistory = true }.font(.subheadline)
                    .confirmationDialog("Очистить историю поиска?", isPresented: $clearHistory) {
                        Button("Очистить всё", role: .destructive) {
                            saveHistory([])
                            recentResults.removeAll()
                        }
                    }
            }
            ForEach(history, id: \.self) { value in
                HStack(spacing: 8) {
                    Button {
                        input = value
                        kind = .all
                        saveHistory([value] + history.filter { $0 != value })
                    } label: {
                        Label(value, systemImage: "clock.arrow.circlepath").lineLimit(1)
                            .frame(maxWidth: .infinity, minHeight: 40, alignment: .leading).contentShape(Rectangle())
                    }
                    Button {
                        saveHistory(history.filter { $0 != value })
                        recentResults.removeAll { $0.key.hasSuffix("/" + value) }
                    } label: {
                        Image(systemName: "xmark").font(.footnote).foregroundStyle(.secondary)
                            .frame(width: 44, height: 44).contentShape(Rectangle())
                    }.accessibilityLabel("Удалить запрос " + value)
                }.buttonStyle(.plain)
            }
        }
    }
    @Environment(\.accessibilityReduceMotion) private var still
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
    @AppStorage("bandcampRevision") private var bandcampRevision = 0
    private let source = CatalogSource.combined
    private struct RecentResult {
        let key: String
        let result: CatalogResults
        let time = Date()
    }
    @ViewState private var recentResults: [RecentResult] = []
    @ViewState private var activeSearch = ""
    private var query: String { input.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var permalink: Bool { SoundCloud.path(query) != nil }
    private var saved: [Track] {
        guard !query.isEmpty, !query.contains("://") else { return [] }
        let matchesQuery = SearchSpelling.matcher(query)
        var seen = Set<String>()
        var matches: [Track] = []
        for list in [offline.items.map(\.track), account.favorites, account.listening.map(\.track)] {
            for song in list where seen.insert(song.id).inserted {
                let label = song.title + " " + song.artist
                if matchesQuery(label) {
                    matches.append(song)
                    if matches.count == 5 { return matches }
                }
            }
        }
        return matches
    }
    private var searchKey: String { kind.rawValue + "/" + query }
    @MainActor private func display(_ result: CatalogResults, query: String, preview: [Track]) {
        songs = preview.isEmpty ? result.songs : CatalogResults.merge([result.songs, preview], query: query)
        mixed = result.hits
        groups = mixed.compactMap(\.item)
        if !songs.isEmpty || !groups.isEmpty { status = "" }
    }
    @ViewState private var songs: [Track] = []
    @ViewState private var groups: [CollectionItem] = []
    @ViewState private var status = ""
    @ViewState private var retry = 0
    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 14) {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack {
                        ForEach(permalink ? [Kind.track] : Kind.allCases, id: \.self) { k in
                            Button(k.label) { kind = k }.font(.subheadline.bold()).padding(10)
                                .foregroundStyle(kind == k ? canvas : Color.primary)
                                .background(kind == k ? accent : Color.primary.opacity(0.08), in: Capsule())
                        }
                    }
                }
                .onChange(of: permalink) { kind = permalink ? .track : .all }
                .animation(still ? nil : .spring(duration: 0.26), value: kind)
                if input.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    recentQueries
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
                } else if let id = SoundCloud.albumID(query) {
                    NavigationLink("Открыть альбом") { Detail(id: id, kind: .album) }
                } else if let id = PlaylistLink.id(input) {
                    NavigationLink("Открыть плейлист") { Detail(id: id, kind: .playlist) }
                } else {
                    let local = (kind == .track || kind == .all) ? saved : []
                    if !local.isEmpty {
                        Text("В медиатеке и истории").font(.title3.bold())
                        SongRows(songs: local, limit: 5)
                    }
                    if !status.isEmpty { Text(status).foregroundStyle(.secondary) }
                    if permalink {
                        SongRows(songs: songs)
                    } else if kind == .all {
                        let artists = mixed.filter { $0.kind == .artist }.compactMap(\.item)
                        if !artists.isEmpty {
                            sectionLink(.artist)
                            ArtistRail(items: artists)
                        }
                        if !songs.isEmpty {
                            sectionLink(.track)
                            SongRows(songs: songs, limit: 5, onPlay: rememberQuery)
                        }
                        ForEach([Kind.album, .playlist], id: \.self) { category in
                            let list = mixed.filter { $0.kind == category }.compactMap(\.item)
                            if !list.isEmpty {
                                sectionLink(category)
                                if category == .album {
                                    ReleaseRail(title: "", items: list)
                                } else {
                                    GroupRows(items: Array(list.prefix(3)), kind: category)
                                }
                            }
                        }
                    } else {
                        SongRows(songs: songs, onPlay: rememberQuery)
                        GroupRows(items: groups, kind: kind)
                    }
                }
            }.padding(16)
        }.scrollDismissesKeyboard(.immediately).background { MusicBackdrop() }.navigationTitle("Поиск")
            .searchable(text: $input, placement: .navigationBarDrawer(displayMode: .always),
                        prompt: "Песня, артист или ссылка")
            .autocorrectionDisabled().onSubmit(of: .search) {
                rememberQuery()
                if activeSearch != searchKey { retry += 1 }
            }
            .onChange(of: historyKey, initial: true) { old, key in
                if old != key { recentResults = []; input = ""; clearHistory = false }
                history = UserDefaults.standard.stringArray(forKey: key) ?? []
            }
            .onChange(of: bandcampRevision) { recentResults = []; retry += 1 }
            .task(id: "\(retry)/\(searchKey)") {
                let q = query
                let key = searchKey
                let category: Kind = permalink ? .track : kind
                activeSearch = key
                defer { if !Task.isCancelled { activeSearch = "" } }
                songs = []; groups = []; mixed = []; status = ""
                guard !q.isEmpty, SoundCloud.albumID(q) == nil, PlaylistLink.id(q) == nil else { return }
                guard !q.contains("://") || permalink else { status = "Вставь ссылку на трек или альбом SoundCloud или плейлист Spotify или YouTube."; return }
                recentResults.removeAll { Date().timeIntervalSince($0.time) > 90 }
                let entry = recentResults.first { $0.key == key }
                let cached = entry?.result
                let preview = category == .track ? recentResults.first { $0.key == Kind.all.rawValue + "/" + q }?.result.songs ?? [] : []
                if let cached {
                    display(cached, query: q, preview: preview)
                    if let entry, cached.unavailable.isEmpty, Date().timeIntervalSince(entry.time) < 30 { return }
                } else {
                    songs = preview
                    if songs.isEmpty { status = "Ищем…" }
                }
                do {
                    try await Task.sleep(for: .milliseconds(150))
                    let result = try await Worker.live.results(q, kind: category, source: source,
                                                               collection: Bandcamp.saved(owner: account.uid)) { partial in
                        guard !Task.isCancelled, searchKey == key, cached == nil else { return }
                        display(partial, query: q, preview: preview)
                    }
                    try Task.checkCancellation()
                    guard searchKey == key else { return }
                    if !result.songs.isEmpty || !result.hits.isEmpty {
                        recentResults.removeAll { $0.key == key }
                        recentResults.insert(RecentResult(key: key, result: result), at: 0)
                        recentResults = Array(recentResults.prefix(12))
                    } else if cached != nil && !result.unavailable.isEmpty { return }
                    display(result, query: q, preview: preview)
                    if groups.isEmpty && songs.isEmpty && (saved.isEmpty || (category != .track && category != .all)) {
                        status = result.unavailable.isEmpty ? "Ничего не найдено" : "Нет ответа от " + result.unavailable.joined(separator: ", ")
                    }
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
