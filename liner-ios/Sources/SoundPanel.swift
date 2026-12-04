import SwiftUI

struct SoundPanel: View {
    @EnvironmentObject var player: Player
    @ViewState private var name = ""
    @ViewState private var naming = false
    private func apply(_ bands: [Float]) {
        player.sound.bands = bands
        player.sound.enabled = true
    }
    var body: some View {
        Form {
            Section {
                if !player.routeName.isEmpty { LabeledContent("Сейчас играет", value: player.routeName) }
                Text("Громкость плеера · \(Int(player.level * 100)) %")
                Slider(value: Binding(get: { player.level }, set: player.volume), in: 0...1)
                Text("Скорость · \(player.rate.formatted())×")
                Slider(value: Binding(get: { player.rate }, set: player.speed), in: 0.5...2, step: 0.01)
                Toggle("Сохранять тон при смене скорости", isOn: $player.preservePitch)
                Text("Сдвиг тона · \(player.sound.shift, specifier: "%+.1f") полутонов")
                Slider(value: $player.sound.shift, in: -12...12, step: 0.1)
                Text("Реверберация · \(Int(player.sound.reverb)) %")
                Slider(value: $player.sound.reverb, in: 0...100, step: 1)
                Button("Сбросить скорость, тон и реверберацию") {
                    player.speed(1); player.sound.shift = 0; player.sound.reverb = 0
                }
            } footer: {
                Text(player.effectStatus ?? "Эффекты для онлайн-трека включаются после загрузки аудио. Это расходует дополнительный трафик.")
            }
            Section {
                Toggle("Эквалайзер", isOn: $player.sound.enabled)
                Menu("Выбрать настройки") {
                    Button("Без усиления") { apply(Sound.flat) }
                    ForEach(Sound.presets.indices, id: \.self) { i in
                        Button(Sound.presets[i].0) { apply(Sound.presets[i].1) }
                    }
                }
                ForEach(Sound.frequencies.indices, id: \.self) { i in
                    HStack {
                        Text("\(Int(Sound.frequencies[i]))").frame(width: 50, alignment: .leading)
                        Slider(value: $player.sound.bands[i], in: -12...12, step: 0.5)
                            .accessibilityLabel("\(Int(Sound.frequencies[i])) герц")
                        Text("\(player.sound.bands[i], specifier: "%+.1f")").frame(width: 46)
                    }.font(.caption.monospacedDigit()).disabled(!player.sound.enabled)
                }
            } header: { Text("Частота в Гц · усиление в дБ") }
            Section("Мои настройки") {
                ForEach(player.sound.custom.keys.sorted(), id: \.self) { key in
                    Button(key) { if let bands = player.sound.custom[key] { apply(bands) } }
                        .swipeActions { Button("Удалить", role: .destructive) { player.sound.custom[key] = nil } }
                }
                Button("Сохранить текущие полосы") { name = ""; naming = true }
                    .disabled(player.sound.custom.count >= 12)
            }
        }.navigationTitle("Звук")
            .alert("Новая настройка", isPresented: $naming) {
                TextField("Название", text: $name)
                let key = name.trimmingCharacters(in: .whitespacesAndNewlines)
                Button("Сохранить") { player.sound.custom[key] = player.sound.bands }
                    .disabled(key.isEmpty || key.count > 24 || player.sound.custom[key] != nil)
                Button("Отмена", role: .cancel) {}
            }
    }
}
