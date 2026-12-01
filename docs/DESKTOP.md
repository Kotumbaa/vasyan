# Desktop-клиенты (`liner-desktop` и `liner-desktop-rs`)

## 1. `liner-desktop` (Electron + React + Vite, бренд `vasyan`)

### Структура
```text
liner-desktop\
├── docs\                         # DESIGN.md, FAQ.md, I18N.md, PRIVACY.md, STORAGE.md
├── electron\                     # Main/Preload процесс Electron и нативные модули
│   ├── main.ts, preload.ts       # Точка входа Electron и IPC bridge
│   ├── lan-connect.ts            # UDP beacon (45788) + WebSocket сервер (45789)
│   ├── bundle-manager.ts         # Загрузка локального dist/index.html (remote bundle отключён)
│   ├── signer.ts, crypto.ts      # Подпись edge-запросов и криптография
│   ├── auth-session-*.ts         # Хранение и IPC auth-сессии
│   ├── local-tracks\             # Импорт, метаданные, протокол и библиотека локальных треков
│   ├── saved-tracks\             # Офлайн-кэш сохранённых треков
│   ├── youtube\                  # BotGuard / YT-утилиты
│   ├── compositor\               # Поддержка Hyprland/Sway и overlay
│   └── netprobe\, netsim\        # Сетевая диагностика
└── src\                          # Feature-Sliced React-фронтенд
    ├── app\                      # Инициализация и провайдеры
    ├── assets\                   # animations, fonts (SF Pro / Roboto Flex)
    ├── entities\                 # artist, playlist, track, user
    ├── features\                 # artist, auth, collection, connectivity, covers, discord, home,
    │                             # human-check, library, lyrics, navigation, overlay, player,
    │                             # search, settings, shortcuts, touchbar, updater, youtube-auth
    ├── languages\locales\        # Локализации
    ├── shared\                   # api, cache, config, contracts, effects, hooks, lib, media,
    │                             # presence, storage, telemetry, types, ui, utils, youtube
    └── widgets\                  # app-frame, fullscreen-player, header, mini-player,
                                  # player-bar, right-drawer, settings-modal, sidebar
```

### Ключевые механизмы `liner-desktop`
- **Громкость и сэмплирование:** `innertubeAudioFormats` / `webRemixAudio` / `tvPlayerResponse` извлекают `loudnessDb` (`playerConfig.audioConfig`) и прокидывают через `PlaybackStream`. `PlayerRuntime` кэширует `trackLoudnessDb` (до 200 треков), при отсутствии `loudnessDb` запускает сэмплирование `sampleTrackLoudnessDb` (`loudnessSampler.ts` через HTTP Range / Web Audio `decodeAudioData`) и синхронизирует с воркером (`POST /v1/stream/loudness`). Целевая громкость масштабируется в `effectiveVolume()` (`10 ** (-loudnessDb / 20)` в `[0.25, 1.0]`, либо `0.9` при отсутствии `loudnessDb`). `pitchShifter.ts` (`GRAPH_VERSION = 3`) пропускает выход через `DynamicsCompressorNode` limiter (`threshold -2 dB, ratio 4:1`).
- **Рекомендации:** `playerEngine.startMyWave` + `wave:<vibe>` в `radioMode.ts` интегрированы в автодозаправку `radioMode`.
- **Упаковка Windows:** `electron-builder --win` падает с `EBUSY`, если запущен `liner-desktop/release/win-unpacked/liner.exe` — закрывать `liner.exe` (включая трей) перед сборкой.

---

## 2. `liner-desktop-rs` (Rust + `iced` + `rodio` + `symphonia`, ветка `desktop-rust`)

Нативный лёгкий десктоп-клиент без Electron/Chromium:
```text
liner-desktop-rs\
├── Cargo.toml                    # iced 0.13 (tiny-skia, tokio, image), reqwest 0.12 (system-proxy, socks), rodio 0.20, symphonia 0.5
└── src\
    ├── main.rs                   # UI на iced, вкладки (Главная, Поиск, Медиатека, Очередь, Настройки, Дебаг, Моя волна)
    ├── api.rs                    # HTTP-клиент к liner-worker
    ├── innertube.rs              # Прямой YouTube Innertube (ANDROID_VR, IOS, VISIONOS), visitorData (sw.js_data, TTL 5.5h), таймаут 12s
    ├── audio.rs                  # Потоковый декодер symphonia + вывод rodio (Audio OutputStream)
    ├── models.rs                 # Доменные модели треков/плейлистов/сессии
    ├── storage.rs                # Локальное хранение сессии и состояния
    └── logger.rs                 # Логирование в %APPDATA%\vasyan-rs\debug.log и вкладку «Дебаг»
```

### Особенности `liner-desktop-rs`
- `reqwest` использует `system-proxy` и `socks` (подхватывает системный прокси Windows, например `127.0.0.1:10809` для `xray`), таймаут Innertube — `12s`.
- Бинарник release-сборки: `liner-desktop-rs/target/release/vasyan.exe`.
