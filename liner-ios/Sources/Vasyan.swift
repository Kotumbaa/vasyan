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
    @ViewState private var submitting = false
    @ViewState private var registering = false
    @ViewState private var username = ""

    var body: some View {
        NavigationStack {
            Form {
                if let user = account.session?.user {
                    Text(user.displayName ?? user.username ?? "Аккаунт Vasyan")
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
                    Toggle("Готовить следующий трек", isOn: $player.prefetch)
                    Toggle("Сохранять тональность", isOn: $player.preservePitch)
                }
                LabeledContent("Версия Vasyan", value: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "—")
            }.disabled(submitting).navigationTitle("Аккаунт")
                .toolbar { Button("Готово") { dismiss() }.disabled(submitting) }
        }.interactiveDismissDisabled(submitting)
    }
}
