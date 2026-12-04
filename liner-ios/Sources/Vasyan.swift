import SwiftUI

// Use the property wrapper across SDKs, including SDKs with a State macro.
typealias ViewState<Value> = SwiftUI.State<Value>

let mint = Color(red: 0.55, green: 0.94, blue: 0.92)
let ink = Color(red: 0.051, green: 0.059, blue: 0.078)

let canvas = Color(uiColor: UIColor { traits in
    traits.userInterfaceStyle == .dark ? UIColor(red: 0.051, green: 0.059, blue: 0.078, alpha: 1) : .systemBackground
})
let accent = Color(uiColor: UIColor { traits in
    traits.userInterfaceStyle == .dark ? UIColor(red: 0.55, green: 0.94, blue: 0.92, alpha: 1)
        : UIColor(red: 0.0, green: 0.42, blue: 0.47, alpha: 1)
})

@main
struct Vasyan: App {
    @AppStorage("appearance") private var appearance = 0
    @StateObject private var player = Player()
    @StateObject private var lan = Connect()
    @StateObject private var account = Account()
    var body: some Scene {
        WindowGroup {
            Library().environmentObject(player).environmentObject(account).environmentObject(lan).environmentObject(Offline.shared)
                .preferredColorScheme(appearance == 0 ? nil : appearance == 1 ? .light : .dark).tint(accent)
        }
    }
}

struct AccountPage: View {
    @AppStorage("appearance") private var appearance = 0
    @EnvironmentObject private var player: Player
    @EnvironmentObject private var account: Account
    @Environment(\.dismiss) private var dismiss
    @ViewState private var name = ""
    @ViewState private var password = ""
    @ViewState private var error: String?
    @AppStorage("preview") private var preview = false
    @AppStorage("emptyStart") private var emptyStart = false
    @ViewState private var clearing = false
    @ViewState private var submitting = false
    @ViewState private var registering = false
    @ViewState private var username = ""

    var body: some View {
        NavigationStack {
            Form {
                if let user = account.session?.user {
                    Text(user.displayName ?? user.username ?? "Аккаунт Vasyan")
                    NavigationLink("Изменить профиль") { ProfileEditor() }
                    PrivacySettings(uid: user.id)
                    Button("Выйти на этом устройстве", role: .destructive) {
                        do { try account.logout(); dismiss() }
                        catch { self.error = error.localizedDescription }
                    }.disabled(account.busy)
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
                Section("Приложение") {
                    Picker("Оформление", selection: $appearance) {
                        Text("Как на iPhone").tag(0)
                        Text("Светлое").tag(1)
                        Text("Тёмное").tag(2)
                    }
                    Toggle("Ровная громкость", isOn: $player.normalized)
                    Toggle("Строки песни под обложкой", isOn: $preview)
                    Toggle("Похожие треки в конце очереди", isOn: $player.similar)
                    Toggle("Начинать с пустой очереди", isOn: $emptyStart)
                    Toggle("Готовить следующий трек", isOn: $player.prefetch)
                    Toggle("Сохранять тональность", isOn: $player.preservePitch)
                }
                Section {
                    NavigationLink("Эквалайзер, скорость и тон") { SoundPanel() }
                    Picker("Источник аудио", selection: $player.source) {
                        ForEach(AudioSource.allCases, id: \.self) { Text($0.rawValue).tag($0) }
                    }
                    Picker("Автокэш", selection: $player.cacheMB) {
                        Text("Выключен").tag(0)
                        ForEach([128,512,1024,2048], id: \.self) { Text("\($0) МБ").tag($0) }
                    }
                    Button("Очистить аудиокэш", role: .destructive) { clearing = true }
                        .confirmationDialog("Очистить автокэш всех аккаунтов? Скачанные вручную треки останутся.", isPresented: $clearing, titleVisibility: .visible) {
                            Button("Очистить", role: .destructive) { player.trimCache(0) }
                        }
                } footer: {
                    Text("Источник меняется со следующего трека. YouTube получает ID видео, при ошибке используется сервер Vasyan. Автокэш расходует дополнительный трафик, в том числе мобильный. Лимит общий для устройства.")
                }
                NavigationLink("Журнал плеера") {
                    List {
                        if player.eventsLog.isEmpty { Text("Событий пока нет") }
                        ForEach(Array(player.eventsLog.enumerated()), id: \.offset) { _, entry in
                            Text(entry).font(.footnote.monospacedDigit())
                        }
                    }.navigationTitle("Журнал плеера")
                }
                LabeledContent("Версия Vasyan", value: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "—")
            }.disabled(submitting).navigationTitle("Аккаунт")
                .toolbar { Button("Готово") { dismiss() }.disabled(submitting) }
        }.interactiveDismissDisabled(submitting)
    }
}

struct ProfileEditor: View {
    struct Details: Decodable { let username, displayName, bio, avatarUrl: String? }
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
                let p = try await account.authorized { token in
                    try JSONDecoder().decode(Details.self, from: await Worker.live.call("me", token: token))
                }
                username = p.username ?? ""; name = p.displayName ?? ""
                bio = p.bio ?? ""; avatar = p.avatarUrl ?? ""
                original = values
            } catch { issue = error.localizedDescription }
        }
    }
}
