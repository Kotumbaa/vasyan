import SwiftUI

// Use the property wrapper across SDKs, including SDKs with a State macro.
typealias ViewState<Value> = SwiftUI.State<Value>

let mint = Color(red: 0.55, green: 0.94, blue: 0.92)
let ink = Color(red: 0.051, green: 0.059, blue: 0.078)

let canvas = Color(uiColor: UIColor { traits in
    traits.userInterfaceStyle == .dark ? UIColor(red: 0.051, green: 0.059, blue: 0.078, alpha: 1) : .systemBackground
})
let accent = Color(uiColor: UIColor { traits in
    traits.userInterfaceStyle == .dark ? UIColor(white: 0.94, alpha: 1) : UIColor(white: 0.12, alpha: 1)
})

@main
struct Vasyan: App {
    @AppStorage("appearance") private var appearance = 2
    @StateObject private var player = Player()
    @StateObject private var lan = Connect()
    @StateObject private var account = Account()
    var body: some Scene {
        WindowGroup {
            Library().environmentObject(player).environmentObject(account).environmentObject(lan).environmentObject(Offline.shared)
                .task { await Worker.live.diagnoseCatalogIfRequested() }
                #if PLAYBACK_DIAGNOSTICS
                .task { await AudioSource.checkStatusesIfRequested() }
                #endif
                .preferredColorScheme(appearance == 0 ? nil : appearance == 1 ? .light : .dark).tint(accent)
        }
    }
}

struct AccountPage: View {
    @AppStorage("appearance") private var appearance = 2
    @EnvironmentObject private var player: Player
    @EnvironmentObject private var account: Account
    @Environment(\.dismiss) private var dismiss
    @ViewState private var name = ""
    @ViewState private var password = ""
    @ViewState private var error: String?
    @AppStorage("opaqueBackground") private var solid = false
    @AppStorage("preview") private var preview = true
    @AppStorage("wave.mood") private var waveMood = Mood.all
    @AppStorage("wave.avoidRecent") private var avoidRecent = true
    @AppStorage("emptyStart") private var emptyStart = false
    @ViewState private var renew = false
    @ViewState private var collectionName: String?
    @EnvironmentObject private var offline: Offline
    @ViewState private var clearing = false
    @ViewState private var cacheUsage: (count: Int, bytes: Int64)?
    @ViewState private var submitting = false
    @ViewState private var registering = false
    @ViewState private var username = ""

    var body: some View {
        NavigationStack {
            Form {
                if let user = account.session?.user {
                    NavigationLink { ProfileEditor() } label: {
                        HStack(spacing: 15) {
                            ProfileBadge(user: user).scaleEffect(1.5).frame(width: 48, height: 48)
                            VStack(alignment: .leading, spacing: 4) {
                                Text(user.displayName ?? user.username ?? "Vasyan").font(.headline)
                                Text("Изменить профиль").font(.subheadline).foregroundStyle(.secondary)
                            }
                        }.padding(.vertical, 6)
                    }
                } else {
                    Section {
                        Picker("Действие", selection: $registering) {
                            Text("Вход").tag(false)
                            Text("Регистрация").tag(true)
                        }.pickerStyle(.segmented)
                        if registering {
                            TextField("Имя пользователя", text: $username)
                                .autocorrectionDisabled().textInputAutocapitalization(.never)
                            Text("Новый профиль по умолчанию публичный. Видимость можно изменить после регистрации.")
                                .font(.footnote)
                        }
                        TextField(registering ? "Почта" : "Почта или имя пользователя", text: $name).autocorrectionDisabled()
                            #if os(iOS)
                            .textInputAutocapitalization(.never).textContentType(.username)
                            #endif
                        SecureField("Пароль Vasyan", text: $password)
                            #if os(iOS)
                            .textContentType(.password)
                            #endif
                    } footer: {
                        Text("Данные аккаунта Vasyan отправляются на \(Worker.host).")
                    }
                    Button(submitting ? "Подожди…" : registering ? "Создать аккаунт" : "Войти") {
                        error = nil
                        submitting = true
                        Task {
                            defer { submitting = false; password = "" }
                            do {
                                try await account.login(name.trimmingCharacters(in: .whitespacesAndNewlines), password, register: registering ? username : nil)
                                dismiss()
                            } catch { self.error = error.localizedDescription }
                        }
                    }.disabled(submitting || name.isEmpty || password.isEmpty || (registering && username.isEmpty))
                }
                if let error { Text(error).foregroundStyle(.orange) }
                Section("Интерфейс") {
                    Picker("Оформление", selection: $appearance) {
                        Text("Как на iPhone").tag(0)
                        Text("Светлое").tag(1)
                        Text("Тёмное").tag(2)
                    }
                    Toggle("Плотный фон", isOn: $solid)
                    Toggle("Строки песни под обложкой", isOn: $preview)
                }
                Section("Поиск и рекомендации") {
                    Picker("Моя волна", selection: $waveMood) {
                        ForEach(Mood.allCases, id: \.self) { Text($0.label).tag($0) }
                    }
                    Toggle("В волне пропускать последние 5 треков", isOn: $avoidRecent)
                }
                Section("Воспроизведение") {
                    NavigationLink { SoundPanel() } label: {
                        Label("Эквалайзер и эффекты", systemImage: "slider.vertical.3")
                    }
                    Toggle("Ровная громкость", isOn: $player.normalized)
                    Toggle("Сохранять тональность", isOn: $player.preservePitch)
                    Toggle("Похожие треки в конце очереди", isOn: $player.similar)
                    Toggle("Начинать с пустой очереди", isOn: $emptyStart)
                    Toggle("Готовить следующий трек", isOn: $player.prefetch)
                    Toggle("Crossfade", isOn: $player.crossfade).disabled(!player.prefetch)
                    Toggle("Пропускать недоступные треки", isOn: $player.skipUnavailable)
                }
                Section {
                    Picker("Источник аудио", selection: $player.source) {
                        ForEach(AudioSource.allCases, id: \.self) { Text($0.rawValue).tag($0) }
                    }
                    Picker("Автокэш", selection: $player.cacheMB) {
                        Text("Выключен").tag(0)
                        ForEach([128,512,1024,2048], id: \.self) { Text("\($0) МБ").tag($0) }
                    }
                    Button("Обновить скачанные треки", systemImage: "arrow.triangle.2.circlepath") { renew = true }
                        .disabled(offline.remaining > 0 || !offline.pending.isEmpty || !offline.items.contains { !$0.track.local })
                        .confirmationDialog("Скачать треки заново?", isPresented: $renew, titleVisibility: .visible) {
                            Button("Обновить") {
                                offline.downloadAll(offline.items.map(\.track), replacing: true)
                                dismiss()
                            }
                        } message: {
                            Text("Используется текущий источник. Проверь Wi-Fi. Прежняя версия каждой песни останется до успешной загрузки. Файлы с iPhone останутся без изменений.")
                        }
                    LabeledContent("Аудиокэш") {
                        if let usage = cacheUsage {
                            Text(usage.count == 0 ? "Пусто" : "Треков · \(usage.count) · " +
                                ByteCountFormatter.string(fromByteCount: usage.bytes, countStyle: .binary))
                        } else { ProgressView().controlSize(.small) }
                    }.task(id: player.cacheVersion) {
                        let usage = await Task.detached(priority: .utility) { AudioCache.shared.usage() }.value
                        if !Task.isCancelled { cacheUsage = usage }
                    }
                    Button("Очистить аудиокэш", role: .destructive) { clearing = true }
                        .confirmationDialog("Очистить автокэш всех аккаунтов? Скачанные вручную треки останутся.", isPresented: $clearing, titleVisibility: .visible) {
                            Button("Очистить", role: .destructive) { player.trimCache(0) }
                        }
                } header: { Text("Источник и загрузки") } footer: {
                    Text("По умолчанию источник выбирается автоматически. Для песен из Spotify подбирается запись по артисту, названию и длительности. В режимах YouTube и «Автоматически» YouTube получает ID видео. Выбери Vasyan, чтобы слушать только через сервер. Настройка действует со следующего трека. Автокэш расходует дополнительный трафик, в том числе мобильный. Лимит общий для устройства.")
                }
                SavedBandcampCollection(owner: account.uid, username: $collectionName).id(account.uid)
                if let uid = account.uid {
                    PrivacySettings(uid: uid)
                    Button("Выйти на этом устройстве", role: .destructive) {
                        do { try account.logout(); dismiss() }
                        catch { self.error = error.localizedDescription }
                    }.disabled(account.busy)
                }
                NavigationLink("Журнал плеера") {
                    List {
                        if player.eventsLog.isEmpty { Text("Событий пока нет") }
                        ForEach(Array(player.eventsLog.enumerated()), id: \.offset) { _, entry in
                            Text(entry).font(.footnote.monospacedDigit())
                        }
                    }.navigationTitle("Журнал плеера")
                }
                BuildSettings()
            }.disabled(submitting).navigationTitle("Настройки")
                .task(id: account.uid) { collectionName = Bandcamp.saved(owner: account.uid)?.username }
                .toolbar { Button("Готово") { dismiss() }.disabled(submitting) }
        }.interactiveDismissDisabled(submitting)
    }
}

private struct BuildSettings: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @ViewState private var checking = false
    @ViewState private var status = ""
    @ViewState private var available = false
    private let local = IPhoneBuild(
        version: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "—",
        number: Int(Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "") ?? 0
    )

    var body: some View {
        Section {
            LabeledContent("Версия Vasyan", value: "\(local.version) (\(local.number))")
            Button {
                checking = true
                available = false
                status = ""
                Task {
                    defer { checking = false }
                    do {
                        let found = try await IPhoneBuild.latest()
                        available = found.newer(than: local)
                        status = available ? "Доступна версия \(found.version) (\(found.number)). Установи её с Mac через Xcode."
                                           : "Установлена актуальная версия."
                    } catch { status = "Не удалось проверить версию. Повтори позже." }
                }
            } label: {
                HStack {
                    Label("Проверить обновления", systemImage: "arrow.triangle.2.circlepath")
                    Spacer()
                    if checking { ProgressView() }
                }
            }.disabled(checking)
            if available {
                Link("Открыть проект для iPhone", destination: URL(string: "https://github.com/Kotumbaa/vasyan/tree/ios-native/liner-ios")!)
            }
        } footer: {
            Text(status.isEmpty ? "Проверка версии для iPhone на GitHub запускается вручную." : status)
        }
        .animation(reduceMotion ? nil : .spring(duration: 0.3), value: checking)
    }
}

struct ProfileEditor: View {
    @EnvironmentObject var account: Account
    @Environment(\.dismiss) var dismiss
    @ViewState private var username = ""
    @ViewState private var name = ""
    @ViewState private var bio = ""
    @ViewState private var avatar = ""
    @ViewState private var original: [String:String]?
    @ViewState private var issue: String?
    @ViewState private var busy = false
    private var values: [String:String] {
        ["username":username, "displayName":name, "bio":bio, "avatarUrl":avatar]
    }
    var body: some View {
        Form {
            if original != nil {
                TextField("Имя пользователя", text: $username).textInputAutocapitalization(.never).autocorrectionDisabled()
                TextField("Отображаемое имя", text: $name)
                TextField("О себе", text: $bio, axis: .vertical)
                TextField("Ссылка на аватар (HTTPS)", text: $avatar).keyboardType(.URL)
                    .textInputAutocapitalization(.never).autocorrectionDisabled()
                Button("Сохранить") {
                    busy = true
                    Task {
                        defer { busy = false }
                        do {
                            try await account.saveProfile(values.filter { original?[$0.key] != $0.value })
                            dismiss()
                        } catch { issue = error.localizedDescription }
                    }
                }.disabled(values == original || (!avatar.isEmpty && URL(string: avatar)?.scheme != "https"))
            } else if issue == nil { ProgressView() }
            if let issue { Text(issue).foregroundStyle(.orange) }
        }.disabled(busy).navigationTitle("Профиль").task {
            do {
                let p = try await account.loadProfile()
                username = p.username ?? ""; name = p.displayName ?? ""
                bio = p.bio ?? ""; avatar = p.avatarUrl ?? ""
                original = values
            } catch { issue = error.localizedDescription }
        }
    }
}

private struct SavedBandcampCollection: View {
    let owner: String?
    @AppStorage("bandcampRevision") private var revision = 0
    @Binding var username: String?
    @ViewState private var confirming = false
    @ViewState private var failed = false

    var body: some View {
        if let username {
            Section("Коллекция Bandcamp") {
                LabeledContent("Подключено", value: username)
                Button("Отключить коллекцию", role: .destructive) { confirming = true }
                    .confirmationDialog("Отключить коллекцию Bandcamp?", isPresented: $confirming, titleVisibility: .visible) {
                        Button("Отключить", role: .destructive) {
                            do {
                                try Bandcamp.store(nil, owner: owner)
                                revision += 1
                                self.username = nil
                            } catch { failed = true }
                        }
                    } message: {
                        Text("Данные доступа будут удалены из связки ключей этого iPhone. Повторное подключение в этой версии недоступно.")
                    }
                if failed { Text("Не удалось удалить данные из связки ключей.").foregroundStyle(.orange) }
            }
        }
    }
}
