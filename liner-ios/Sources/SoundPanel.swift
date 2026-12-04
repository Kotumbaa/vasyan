import SwiftUI

struct SoundPanel: View {
    @EnvironmentObject var player: Player
    @ViewState private var name = ""
    @ViewState private var naming = false
    @ViewState private var selected = 5
    @ViewState private var advanced = false

    private func apply(_ bands: [Float]) {
        var sound = player.sound
        sound.bands = bands
        sound.enabled = true
        player.sound = sound
    }
    private func set(_ index: Int, _ value: Float) {
        selected = index
        var bands = player.sound.bands
        let next = min(12, max(-12, value))
        guard next != bands[index] || !player.sound.enabled else { return }
        bands[index] = next
        apply(bands)
    }
    private var preset: String {
        let sound = player.sound
        if let key = sound.custom.keys.sorted().first(where: { sound.custom[$0] == sound.bands }) { return key }
        if sound.bands == Sound.flat { return "Без усиления" }
        return Sound.presets.first { $0.1 == sound.bands }?.0 ?? "Вручную"
    }
    private var presets: some View {
        Menu {
            Button("Без усиления") { apply(Sound.flat) }
            if !player.sound.custom.isEmpty {
                Section("Мои настройки") {
                    ForEach(player.sound.custom.keys.sorted(), id: \.self) { key in
                        Button(key) { if let bands = player.sound.custom[key] { apply(bands) } }
                    }
                }
            }
            Section("Готовые настройки") {
                ForEach(Sound.presets.indices, id: \.self) { i in
                    Button(Sound.presets[i].0) { apply(Sound.presets[i].1) }
                }
            }
        } label: {
            HStack(spacing: 8) {
                Text(preset).font(.subheadline.bold()).lineLimit(1)
                Image(systemName: "chevron.up.chevron.down").font(.caption2.bold())
            }.padding(.horizontal, 15).frame(minHeight: 42).background(.white.opacity(0.12), in: Capsule())
        }.accessibilityLabel("Выбор настройки, " + preset)
    }

    private func adjust(_ symbol: String, by step: Float) -> some View {
        Button { set(selected, player.sound.bands[selected] + step) } label: {
            Image(systemName: symbol).font(.subheadline.bold()).frame(width: 44, height: 44)
                .background(.white.opacity(0.1), in: Circle())
        }.accessibilityLabel(step > 0 ? "Добавить 0,5 дБ" : "Убавить 0,5 дБ")
            .disabled(abs(player.sound.bands[selected] + step) > 12)
    }

    private var equalizer: some View {
        VStack(spacing: 16) {
            HStack {
                presets
                Spacer(minLength: 6)
                Toggle("Эквалайзер", isOn: $player.sound.enabled).labelsHidden().toggleStyle(.switch)
            }.padding(.horizontal, 8)
            HStack(spacing: 12) {
                adjust("minus", by: -0.5)
                VStack(spacing: 2) {
                    Text(BandScale.title(selected)).font(.subheadline.weight(.medium)).foregroundStyle(mint)
                    Text(BandScale.db(player.sound.bands[selected]))
                        .font(.system(.title, design: .rounded, weight: .semibold)).monospacedDigit()
                        .lineLimit(1).minimumScaleFactor(0.65)
                }.frame(maxWidth: .infinity)
                adjust("plus", by: 0.5)
            }.padding(.horizontal, 14)
            BandEditor(bands: player.sound.bands, enabled: player.sound.enabled, selected: $selected, change: set)
            HStack {
                Button("Сбросить", systemImage: "arrow.counterclockwise") { apply(Sound.flat) }
                    .disabled(player.sound.bands == Sound.flat)
                Spacer()
                Button("Сохранить", systemImage: "bookmark") { name = ""; naming = true }
                    .disabled(player.sound.custom.count >= 12)
            }.font(.subheadline.weight(.medium)).padding(.horizontal, 12).frame(minHeight: 44)
        }.padding(.horizontal, 12).padding(.vertical, 16)
            .foregroundStyle(.white).tint(mint).buttonStyle(.plain)
            .background(LinearGradient(colors: [Color(red: 0.09, green: 0.23, blue: 0.26), ink,
                                               Color(red: 0.11, green: 0.12, blue: 0.23)],
                                       startPoint: .topLeading, endPoint: .bottomTrailing),
                        in: RoundedRectangle(cornerRadius: 30))
    }

    private var effects: some View {
        DisclosureGroup(isExpanded: $advanced) {
            VStack(alignment: .leading, spacing: 12) {
                Text("Громкость · \(Int(player.level * 100)) %")
                Slider(value: Binding(get: { player.level }, set: player.volume), in: 0...1)
                    .accessibilityLabel("Громкость плеера")
                Text("Скорость · \(player.rate.formatted())×")
                Slider(value: Binding(get: { player.rate }, set: player.speed), in: 0.5...2, step: 0.01)
                    .accessibilityLabel("Скорость")
                Text("Тон · \(player.sound.shift, specifier: "%+.1f") полутонов")
                Slider(value: $player.sound.shift, in: -12...12, step: 0.1).accessibilityLabel("Тон")
                Text("Реверберация · \(Int(player.sound.reverb)) %")
                Slider(value: $player.sound.reverb, in: 0...100, step: 1).accessibilityLabel("Реверберация")
                Button("Сбросить эффекты") {
                    player.speed(1); player.sound.shift = 0; player.sound.reverb = 0
                }
            }.font(.subheadline.monospacedDigit()).padding(.top, 20)
        } label: { Label("Скорость, тон и эффекты", systemImage: "slider.horizontal.3").font(.headline) }
            .padding(18).background(.regularMaterial, in: RoundedRectangle(cornerRadius: 22))
    }
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                equalizer
                Text("Потяни точку вверх или вниз. Нажми на частоту, чтобы настроить её с шагом 0,5 дБ.")
                    .font(.footnote).foregroundStyle(.secondary).padding(.horizontal, 8)
                effects
                if !player.sound.custom.isEmpty {
                    Menu("Удалить сохранённую настройку") {
                        ForEach(player.sound.custom.keys.sorted(), id: \.self) { key in
                            Button(key, role: .destructive) { player.sound.custom[key] = nil }
                        }
                    }.font(.subheadline).padding(.horizontal, 8)
                }
                VStack(alignment: .leading, spacing: 6) {
                    if !player.routeName.isEmpty { Label(player.routeName, systemImage: "waveform") }
                    Text(player.effectStatus ?? "Для эффектов онлайн-трек загружается целиком. Это расходует дополнительный трафик.")
                }.font(.footnote).foregroundStyle(.secondary).padding(.horizontal, 8)
            }.padding(14)
        }.background(canvas).navigationTitle("Эквалайзер").navigationBarTitleDisplayMode(.inline)
            .alert("Новая настройка", isPresented: $naming) {
                TextField("Название", text: $name)
                let key = name.trimmingCharacters(in: .whitespacesAndNewlines)
                Button("Сохранить") { player.sound.custom[key] = player.sound.bands }
                    .disabled(key.isEmpty || key.count > 24 || player.sound.custom[key] != nil)
                Button("Отмена", role: .cancel) {}
            }
    }
}

struct BandEditor: View {
    let bands: [Float]
    let enabled: Bool
    @Binding var selected: Int
    let change: (Int, Float) -> Void
    @GestureState private var dragging = false
    private let span: CGFloat = 192
    private let inset: CGFloat = 14

    private func curve(_ points: [CGPoint]) -> Path {
        Path { path in
            path.move(to: points[0])
            for (a,b) in zip(points, points.dropFirst()) {
                let mid = (a.x + b.x) / 2
                path.addCurve(to: b, control1: CGPoint(x: mid, y: a.y), control2: CGPoint(x: mid, y: b.y))
            }
        }
    }
    private func graph(_ width: CGFloat) -> some View {
        let step = width / 10
        let points = bands.indices.map { i in
            CGPoint(x: step * (CGFloat(i) + 0.5), y: inset + BandScale.y(bands[i], height: span))
        }
        let line = curve(points)
        let gradient = LinearGradient(colors: [mint, Color(red: 0.46, green: 0.78, blue: 1),
                                                 Color(red: 0.75, green: 0.63, blue: 1)],
                                      startPoint: .leading, endPoint: .trailing)
        return ZStack(alignment: .topLeading) {
            ForEach(0..<5) { row in
                Rectangle().fill(.white.opacity(row == 2 ? 0.29 : 0.09)).frame(width: width, height: 1)
                    .position(x: width/2, y: inset + CGFloat(row) * span / 4)
            }
            Path { path in
                path.addPath(line)
                path.addLine(to: CGPoint(x: points[9].x, y: inset + span/2))
                path.addLine(to: CGPoint(x: points[0].x, y: inset + span/2))
                path.closeSubpath()
            }.fill(gradient).opacity(enabled ? 0.22 : 0.08)
            ForEach(bands.indices, id: \.self) { i in
                Capsule().fill(i == selected ? mint.opacity(0.38) : .white.opacity(0.18))
                    .frame(width: i == selected ? 4 : 2, height: span)
                    .position(x: points[i].x, y: inset + span/2)
            }
            line.stroke(gradient, style: StrokeStyle(lineWidth: 3, lineCap: .round))
                .opacity(enabled ? 1 : 0.45)
            ForEach(bands.indices, id: \.self) { i in
                let size: CGFloat = i == selected ? (dragging ? 24 : 20) : 14
                Circle().fill(i == selected ? mint : .white)
                    .overlay { if i == selected { Circle().fill(ink).frame(width: 6, height: 6) } }
                    .frame(width: size, height: size).shadow(color: .black.opacity(0.32), radius: 4, y: 2)
                    .position(points[i])
            }
        }.frame(width: width, height: span + inset*2)
            .contentShape(Rectangle())
            .highPriorityGesture(DragGesture(minimumDistance: 0)
                .updating($dragging) { _, state, _ in state = true }
                .onChanged { value in
                    let i = BandScale.index(value.startLocation.x, width: width)
                    selected = i
                    if abs(value.translation.height) > 2 || abs(value.location.y - points[i].y) > 12 {
                        change(i, BandScale.gain(value.location.y - inset, height: span))
                    }
                })
            .accessibilityHidden(true)
    }
    var body: some View {
        HStack(alignment: .top, spacing: 2) {
            ZStack(alignment: .topLeading) {
                ForEach(0..<3) { row in
                    Text(["+12","0","−12"][row]).foregroundStyle(.white.opacity(0.72))
                        .position(x: 12, y: inset + CGFloat(row) * span/2)
                }
                Text("Гц").foregroundStyle(.white.opacity(0.72)).position(x: 12, y: span + 2*inset + 17)
            }.frame(width: 24, height: span + 2*inset + 34).accessibilityHidden(true)
            GeometryReader { geo in
                VStack(spacing: 0) {
                    graph(geo.size.width)
                    HStack(spacing: 0) {
                        ForEach(bands.indices, id: \.self) { i in
                            Text(BandScale.labels[i]).font(.system(size: geo.size.width < 270 ? 9 : 11, weight: .semibold, design: .rounded)).lineLimit(1).minimumScaleFactor(0.72)
                                .foregroundStyle(selected == i ? mint : .white.opacity(0.8))
                                .frame(width: geo.size.width / 10, height: 34).contentShape(Rectangle())
                                .onTapGesture { selected = i }
                                .accessibilityLabel(BandScale.title(i)).accessibilityValue(BandScale.db(bands[i]))
                                .accessibilityAdjustableAction { dir in
                                    change(i, bands[i] + (dir == .increment ? 0.5 : -0.5))
                                }
                                .accessibilityAction(named: "Обнулить") { change(i, 0) }
                        }
                    }
                }
            }.frame(height: span + inset*2 + 34)
        }.font(.system(size: 11, weight: .semibold, design: .rounded).monospacedDigit())
            .sensoryFeedback(.selection, trigger: selected)
            .sensoryFeedback(.selection, trigger: bands[selected] == 0)
    }
}
