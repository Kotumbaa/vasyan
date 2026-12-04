import SwiftUI
import MediaPlayer

@available(iOS 26.1, *)
struct DockPlayer: View {
    @Environment(\.tabViewBottomAccessoryPlacement) private var placement
    let expand: () -> Void
    var body: some View {
        MiniPlayer(compact: placement == .inline, expand: expand)
            .padding(.leading, 10).padding(.trailing, 8)
    }
}

struct MiniPlayer: View {
    @EnvironmentObject private var player: Player
    @EnvironmentObject private var lan: Connect
    var compact = false
    let expand: () -> Void
    var body: some View {
        let remote = lan.remoteSong != nil
        if let song = lan.remoteSong ?? player.track {
            HStack(spacing: 0) {
                Button(action: expand) {
                    HStack(spacing: 10) {
                        Artwork(track: song, radius: 7).frame(width: compact ? 32 : 38)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(song.title).font(.subheadline.weight(.semibold))
                            if !compact {
                                Text(remote ? "\(lan.peer ?? "Компьютер") · \(song.artist)" : player.error ?? song.artist).font(.caption)
                                    .foregroundStyle(player.error == nil ? Color.secondary : .orange)
                            }
                        }.lineLimit(1)
                        Spacer(minLength: 2)
                    }.contentShape(Rectangle())
                }.buttonStyle(.plain)
                    .simultaneousGesture(DragGesture(minimumDistance: 32).onEnded { value in
                        let x = value.translation.width
                        if abs(x) > 50 && abs(x) > abs(value.translation.height) {
                            if remote { lan.command(x < 0 ? "next" : "prev") }
                            else if x < 0 { player.next() } else { player.previous() }
                        } else if value.translation.height < -42 { expand() }
                    })
                if remote {
                    Button { lan.command("toggle") } label: {
                        Image(systemName: lan.remote?.isPlaying == true ? "pause.fill" : "play.fill")
                            .font(.title3).frame(width: 44, height: 44)
                    }.accessibilityLabel("Управление компьютером")
                } else { PlayButton() }
                if !compact {
                    Button { if remote { lan.command("next") } else { player.next() } } label: {
                        Image(systemName: "forward.fill").font(.title3).frame(width: 44, height: 44)
                    }.disabled(!remote && !player.hasNext).accessibilityLabel("Следующий")
                }
            }.tint(.primary).dynamicTypeSize(...DynamicTypeSize.xxLarge)
        }
    }
}

struct PlayButton: View {
    @EnvironmentObject private var player: Player
    var large = false
    var body: some View {
        Button(action: player.toggle) {
            Group {
                if player.loading { ProgressView().controlSize(large ? .large : .regular) }
                else {
                    Image(systemName: player.error != nil ? "arrow.clockwise" : player.playing ? "pause.fill" : "play.fill")
                        .font(.system(size: large ? 47 : 21, weight: .semibold))
                        .contentTransition(.symbolEffect(.replace))
                }
            }.frame(width: large ? 72 : 44, height: large ? 65 : 44).contentShape(Rectangle())
        }.accessibilityLabel(player.error != nil ? "Повторить" : player.playing || player.loading ? "Пауза" : "Слушать")
    }
}

struct Scrubber: View {
    @EnvironmentObject var player: Player
    @ObservedObject var clock: PlaybackTime
    @GestureState private var drag: Double?
    private func time(_ value: Double) -> String {
        let s = Int(min(864000, max(0, value)))
        return String(format: "%d:%02d", s/60, s%60)
    }
    var body: some View {
        let length = max(1, player.duration)
        let part = drag ?? min(1, max(0, clock.seconds / length))
        VStack(spacing: 0) {
            GeometryReader { frame in
                let width = max(1, frame.size.width)
                ZStack(alignment: .leading) {
                    Capsule().fill(.white.opacity(0.24))
                    Capsule().fill(.white).frame(width: width * part)
                }
                .frame(height: drag == nil ? 6 : 11)
                .animation(.spring(duration: 0.25), value: drag != nil)
                .frame(maxHeight: .infinity).contentShape(Rectangle())
                .gesture(DragGesture(minimumDistance: 0)
                    .updating($drag) { value, state, _ in state = min(1, max(0, value.location.x / width)) }
                    .onEnded { value in player.seek(length * value.location.x / width) })
            }.frame(height: 30)
            HStack {
                Text(time(length*part))
                Spacer()
                Text(player.duration > 0 ? "−" + time(length*(1-part)) : "–:––")
            }.font(.caption.monospacedDigit().weight(.medium)).foregroundStyle(.white.opacity(0.72))
        }.disabled(player.duration == 0 || player.loading)
            .accessibilityElement(children: .ignore).accessibilityLabel("Позиция")
            .accessibilityValue(time(clock.seconds))
            .accessibilityAdjustableAction { direction in
                player.seek(clock.seconds + (direction == .increment ? 10 : -10))
            }
    }
}

struct SystemVolume: UIViewRepresentable {
    func makeUIView(context: Context) -> MPVolumeView {
        let view = MPVolumeView()
        view.tintColor = .white
        return view
    }
    func updateUIView(_ view: MPVolumeView, context: Context) {}
}

struct NowPlaying: View {
    let clock: PlaybackTime
    @EnvironmentObject private var player: Player
    @EnvironmentObject private var account: Account
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var fontSize
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @ViewState private var lyrics = false
    @AppStorage("preview") private var preview = false
    @ViewState private var info: Destination?
    @ViewState private var login = false

    struct Destination: Identifiable { let id: String; let kind: Kind }

    private func metadata(_ song: Track) -> some View {
        HStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 3) {
                Button {
                    if let id = song.album?.id { info = .init(id: id, kind: .album) }
                } label: {
                    Text(song.title).font(.title3.bold()).multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true)
                }.buttonStyle(.plain).accessibilityHint("Открыть альбом")
                Button {
                    if let id = song.artists.first?.id { info = .init(id: id, kind: .artist) }
                } label: {
                    Text(song.artist).font(.body.weight(.medium)).multilineTextAlignment(.leading).foregroundStyle(.white.opacity(0.75))
                }.buttonStyle(.plain).accessibilityHint("Открыть артиста")
            }
            Spacer(minLength: 0)
            if !song.local {
                Button {
                    if account.uid == nil { login = true }
                    else { Task { await account.toggle(song) } }
                } label: {
                    Image(systemName: account.contains(song) ? "heart.fill" : "heart").font(.title3)
                        .symbolEffect(.bounce, value: account.contains(song))
                        .frame(width: 44, height: 44)
                }.disabled(account.busy).accessibilityLabel("Избранное")
            }
            SongMenu(song: song).background(.white.opacity(0.16), in: Circle())
        }
    }

    private var transport: some View {
        HStack(spacing: 0) {
            ShuffleButton()
            Spacer(minLength: 4)
            Button(action: player.previous) { Image(systemName: "backward.fill").frame(width: 52, height: 48) }
                .accessibilityLabel("Предыдущий")
            Spacer(minLength: 4)
            PlayButton(large: true)
            Spacer(minLength: 4)
            Button(action: player.next) { Image(systemName: "forward.fill").frame(width: 52, height: 48) }
                .disabled(!player.hasNext).accessibilityLabel("Следующий")
            Spacer(minLength: 4)
            RepeatButton()
        }.font(.system(size: 30))
    }

    private func layout(_ song: Track, size: CGSize) -> some View {
        let compact = size.height < 690 || fontSize.isAccessibilitySize
        let padding: CGFloat = size.width < 370 ? 20 : 28
        let showPreview = preview && !lyrics && !song.local && !compact
        let block = min(size.width-2*padding, max(154, size.height - (compact ? 345 : showPreview ? 480 : 410)))
        return VStack(spacing: compact ? 6 : 11) {
            Button { dismiss() } label: {
                HStack(spacing: 8) {
                    Image(systemName: "chevron.down").font(.caption.weight(.bold))
                    Text(player.mood.map { "Моя волна · " + $0.label } ?? (song.local ? "На iPhone" : player.radio ? "Радио по треку" : "Vasyan"))
                }.font(.footnote.weight(.semibold)).foregroundStyle(.white.opacity(0.8)).frame(minHeight: 30)
            }.accessibilityLabel("Свернуть плеер")
            Spacer(minLength: 0)
            if lyrics {
                InlineLyrics(clock: clock).frame(height: block)
            } else {
                Artwork(track: song, radius: 22, large: true).frame(width: block, height: block)
                    .shadow(color: .black.opacity(0.36), radius: 22, y: 14)
                    .scaleEffect(reduceMotion || player.playing || player.loading ? 1 : 0.9)
                    .animation(.spring(duration: 0.48), value: player.playing || player.loading)
                    .simultaneousGesture(DragGesture(minimumDistance: 32).onEnded { value in
                        let x = value.translation.width
                        if abs(x) > max(54, abs(value.translation.height)) {
                            if x < 0 { player.next() } else { player.previous() }
                        }
                    })
            }
            Spacer(minLength: 6)
            if showPreview { LyricPreview(song: song, clock: clock) { lyrics = true } }
            metadata(song)
            Scrubber(clock: clock).id(song.id)
            transport
            if !compact {
                HStack(spacing: 12) {
                    Image(systemName: "speaker.fill")
                    SystemVolume().frame(height: 30)
                    Image(systemName: "speaker.wave.3.fill")
                }.font(.footnote).foregroundStyle(.white.opacity(0.7))
            }
            Spacer(minLength: 0)
            PlayerTools(lyrics: $lyrics)
            if let error = player.error { Text(error).font(.footnote).fixedSize(horizontal: false, vertical: true) }
        }.padding(.horizontal, padding).padding(.vertical, 12)
            .frame(maxWidth: .infinity, minHeight: size.height)
    }

    var body: some View {
        if let song = player.track {
            GeometryReader { geo in
                ScrollView(showsIndicators: false) { layout(song, size: geo.size) }
                    .scrollBounceBehavior(.basedOnSize)
            }
            .background { Ambient(song: song) }.tint(.white).foregroundStyle(.white)
            .presentationDragIndicator(.visible)
            .sheet(item: $info) { item in NavigationStack { Detail(id: item.id, kind: item.kind) }.tint(mint) }
            .sheet(isPresented: $login) { AccountPage().tint(mint) }
            .onChange(of: song.id) { if song.local { lyrics = false } }
        }
    }
}

struct RemoteListening: View {
    @EnvironmentObject private var lan: Connect
    @Environment(\.dismiss) private var dismiss
    let song: Track
    @ViewState private var position: Double?
    @ViewState private var level: Double?

    var body: some View {
        if let remote = lan.remote {
            GeometryReader { geo in
                ScrollView {
                    VStack(spacing: 20) {
                        Button { dismiss() } label: {
                            Label(lan.peer ?? "Компьютер", systemImage: "laptopcomputer").font(.headline)
                        }
                        Artwork(track: song, radius: 22, large: true)
                            .frame(width: min(geo.size.width - 56, max(150, geo.size.height - 400)))
                            .shadow(color: .black.opacity(0.32), radius: 22, y: 14)
                        VStack(alignment: .leading, spacing: 4) {
                            Text(song.title).font(.title3.bold()).lineLimit(2)
                            Text(song.artist).foregroundStyle(.secondary)
                        }.frame(maxWidth: .infinity, alignment: .leading)
                        let limit = max(1, (remote.durationMs ?? 0)/1000)
                        Slider(value: Binding(get: { min(limit, max(0, position ?? (remote.positionMs ?? 0)/1000)) },
                                              set: { position = $0 }), in: 0...limit) { editing in
                            if !editing { lan.command("seek", seconds: position); position = nil }
                        }.accessibilityLabel("Позиция на компьютере")
                        HStack(spacing: 42) {
                            Button { lan.command("prev") } label: { Image(systemName: "backward.fill") }
                            Button { lan.command("toggle") } label: {
                                Image(systemName: remote.isPlaying == true ? "pause.fill" : "play.fill")
                                    .font(.system(size: 42, weight: .semibold)).frame(width: 58)
                            }
                            Button { lan.command("next") } label: { Image(systemName: "forward.fill") }
                        }.font(.title)
                        HStack {
                            Image(systemName: "speaker.wave.2.fill")
                            Slider(value: Binding(get: { min(1, max(0, level ?? remote.volume ?? 1)) },
                                                  set: { level = $0 }), in: 0...1) { editing in
                                if !editing { lan.command("setVolume", volume: level); level = nil }
                            }.accessibilityLabel("Громкость компьютера")
                        }
                        Button("Продолжить на iPhone", systemImage: "iphone") { lan.transfer(toPhone: true) }
                            .buttonStyle(.bordered)
                    }.padding(28).frame(minHeight: geo.size.height)
                }.scrollBounceBehavior(.basedOnSize)
            }.background { Ambient(song: song) }.tint(.white).presentationDragIndicator(.visible)
                .onChange(of: song.id) { position = nil }
        }
    }
}
