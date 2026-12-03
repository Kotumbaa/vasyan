import SwiftUI

// Use the property wrapper across SDKs, including SDKs with a State macro.
typealias ViewState<Value> = SwiftUI.State<Value>

let mint = Color(red: 0.55, green: 0.94, blue: 0.92)
let ink = Color(red: 0.051, green: 0.059, blue: 0.078)

@main
struct Vasyan: App {
    @StateObject private var player = Player()
    @StateObject private var lan = Connect()
    @StateObject private var account = Account()
    var body: some Scene {
        WindowGroup {
            Library().environmentObject(player).environmentObject(account).environmentObject(lan).environmentObject(Offline.shared)
                .preferredColorScheme(.dark).tint(mint)
        }
    }
}

struct Artwork: View {
    let track: Track
    var radius: CGFloat = 12
    var body: some View {
        Color.white.opacity(0.08).aspectRatio(1, contentMode: .fit)
            .overlay {
                AsyncImage(url: track.artwork) { image in image.resizable().scaledToFill() }
                    placeholder: {
                        LinearGradient(colors: [.indigo, mint.opacity(0.6), ink], startPoint: .topLeading, endPoint: .bottomTrailing)
                            .overlay { Image(systemName: "waveform").resizable().scaledToFit().scaleEffect(0.42) }
                    }
            }
            .clipShape(RoundedRectangle(cornerRadius: radius))
            .accessibilityHidden(true)
    }
}

struct MiniPlayer: View {
    @EnvironmentObject private var player: Player
    let expand: () -> Void
    var body: some View {
        if let track = player.track {
            HStack {
                Button(action: expand) {
                    HStack(spacing: 12) {
                        Artwork(track: track).frame(width: 46)
                        VStack(alignment: .leading, spacing: 4) {
                            Text(track.title).font(.subheadline.bold()).foregroundStyle(.white)
                            Text(player.error ?? track.artist).font(.caption)
                                .foregroundStyle(player.error == nil ? Color.gray : .orange)
                        }.lineLimit(1)
                        Spacer(minLength: 0)
                    }
                }.buttonStyle(.plain)
                PlayButton()
                Button(action: player.next) { Image(systemName: "forward.end.fill").frame(width: 40, height: 44) }
                    .disabled(!player.hasNext).accessibilityLabel("Следующий")
            }.padding(10).background(.regularMaterial, in: RoundedRectangle(cornerRadius: 20))
                .overlay(alignment: .bottom) {
                    MiniProgress(clock: player.time, duration: player.duration)
                        .frame(height: 2).padding(.horizontal, 22)
                }.padding(.horizontal, 10)
        }
    }
}

struct MiniProgress: View {
    @ObservedObject var clock: PlaybackTime
    let duration: Double
    var body: some View {
        GeometryReader { frame in
            Capsule().fill(mint).frame(width: frame.size.width * min(1, max(0, clock.seconds / max(1, duration))))
        }.accessibilityHidden(true)
    }
}

struct PlayButton: View {
    @EnvironmentObject private var player: Player
    var large = false
    var body: some View {
        Button(action: player.toggle) {
            Group {
                if player.loading { ProgressView().tint(ink) }
                else {
                    Image(systemName: player.error != nil ? "arrow.clockwise" : player.playing ? "pause.fill" : "play.fill")
                        .font(.system(size: large ? 30 : 17, weight: .bold)).foregroundStyle(ink)
                }
            }.frame(width: large ? 78 : 44, height: large ? 78 : 44)
                .background(mint, in: Circle())
        }.accessibilityLabel(player.playing || player.loading ? "Пауза" : "Слушать")
    }
}

struct NowPlaying: View {
    @ObservedObject var clock: PlaybackTime
    @EnvironmentObject private var player: Player
    @Environment(\.dismiss) private var dismiss
    @ViewState private var seek: Double?

    private func time(_ value: Double) -> String {
        let s = Int(min(864000, max(0, value)))
        return String(format: "%d:%02d", s/60, s%60)
    }

    var body: some View {
        if let song = player.track {
            ScrollView {
                VStack(alignment: .leading, spacing: 20) {
                    Button { dismiss() } label: {
                        Label("Сейчас играет", systemImage: "chevron.down").font(.headline)
                    }.frame(maxWidth: .infinity)
                    Artwork(track: song, radius: 28)
                        .frame(maxWidth: 370).frame(maxWidth: .infinity)
                        .simultaneousGesture(DragGesture(minimumDistance: 38).onEnded { value in
                            let x = value.translation.width
                            if abs(x) > max(60, abs(value.translation.height)) {
                                if x < 0 { player.next() } else { player.previous() }
                            }
                        })
                        .shadow(color: .black.opacity(0.25), radius: 24, y: 12)
                    VStack(alignment: .leading, spacing: 5) {
                        HStack { Text(song.title).font(.title2.bold()).lineLimit(3); Spacer(); SongMenu(song: song) }
                        Text(song.artist).foregroundStyle(.secondary)
                    }
                    let limit = max(1, player.duration)
                    VStack(spacing: 4) {
                        Slider(value: Binding(get: { min(seek ?? clock.seconds, limit) }, set: { seek = $0 }),
                               in: 0...limit, onEditingChanged: { editing in
                            if !editing, let seconds = seek { player.seek(seconds); seek = nil }
                        }).disabled(player.duration == 0 || player.loading).accessibilityLabel("Позиция")
                        HStack {
                            Text(time(seek ?? clock.seconds))
                            Spacer()
                            Text(time(player.duration))
                        }.font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                    }
                    HStack { ShuffleButton(); Spacer()
                        Button(action: player.previous) { Image(systemName: "backward.end.fill") }
                            .accessibilityLabel("Предыдущий")
                        Spacer(); PlayButton(large: true); Spacer()
                        Button(action: player.next) { Image(systemName: "forward.end.fill") }
                            .disabled(!player.hasNext).accessibilityLabel("Следующий")
                        Spacer(); RepeatButton()
                    }.font(.title).frame(maxWidth: .infinity)
                    PlayerTools()
                    if let error = player.error { Text(error).foregroundStyle(.orange) }
                }.padding(24)
            }
            .background {
                GeometryReader { geo in
                    Artwork(track: song).frame(width: geo.size.width)
                        .scaleEffect(1.7).blur(radius: 62).opacity(0.36)
                }.background(ink).clipped().ignoresSafeArea()
            }
            .onChange(of: song.id) { seek = nil }
            .presentationDragIndicator(.visible)
        }
    }
}

struct AccountPage: View {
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
            }.disabled(submitting).navigationTitle("Аккаунт")
                .toolbar { Button("Готово") { dismiss() }.disabled(submitting) }
        }.interactiveDismissDisabled(submitting)
    }
}
