# Васян на Mac и Windows

В Windows 0.3.2 плеер начинает воспроизведение YouTube MP4 после загрузки первых 64 КиБ и продолжает загрузку при перемотке. При ошибке 403 клиент запрашивает свежий адрес потока. В настройках можно переключаться между Cloudflare и Railway без перезапуска приложения. Вход через YouTube TV временно скрыт.
На Mac и Windows работает единый клиент в `vasyan-desktop/crates/vasyan-gpui`. [Руководство для macOS](MACOS.md) · [Локальная сборка](DEVELOPMENT.md#mac-с-apple-silicon).

С версии 0.3.0 Windows один раз при первом прослушивании проверяет `GET /health`. Если `playbackSnapshots` отсутствует или запрос не удался, клиент отправляет только итог прослушивания. После обновления Worker перезапустите клиент для повторной проверки.

## 1. Архивная версия на Electron

### Структура
```text
vasyan-desktop\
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

### Ключевые механизмы `vasyan-desktop`
- **Громкость и сэмплирование:** `innertubeAudioFormats` / `webRemixAudio` / `tvPlayerResponse` извлекают `loudnessDb` (`playerConfig.audioConfig`) и прокидывают через `PlaybackStream`. `PlayerRuntime` кэширует `trackLoudnessDb` (до 200 треков), при отсутствии `loudnessDb` запускает сэмплирование `sampleTrackLoudnessDb` (`loudnessSampler.ts` через HTTP Range / Web Audio `decodeAudioData`) и синхронизирует с воркером (`POST /v1/stream/loudness`). Целевая громкость масштабируется в `effectiveVolume()` (`10 ** (-loudnessDb / 20)` в `[0.25, 1.0]`, либо `0.9` при отсутствии `loudnessDb`). `pitchShifter.ts` (`GRAPH_VERSION = 3`) пропускает выход через `DynamicsCompressorNode` limiter (`threshold -2 dB, ratio 4:1`).
- **Рекомендации:** `playerEngine.startMyWave` + `wave:<vibe>` в `radioMode.ts` интегрированы в автодозаправку `radioMode`.
- **Упаковка Windows:** `electron-builder --win` падает с `EBUSY`, если запущен `vasyan-desktop/release/win-unpacked/vasyan.exe` — закрывать `vasyan.exe` (включая трей) перед сборкой.

---

## 2. `vasyan-desktop` (Rust + `iced` + `rodio` + `symphonia`, ветка `desktop-rust`)

Нативный лёгкий десктоп-клиент без Electron/Chromium:
```text
vasyan-desktop\
├── Cargo.toml                    # Cargo workspace: vasyan (iced 0.13 UI), crates/vasyan-core, crates/vasyan-gpui
├── assets\                       # Встроенные шрифты sf_pro_*.ttf (iced), geist_*.ttf и ibm_plex_sans_*.ttf (vasyan-gpui), logo.png
├── crates\vasyan-core\           # UI-независимое ядро (общее для iced и GPUI фронтендов)
│   └── src\
│       ├── lib.rs                # Экспорт модулей ядра (без зависимости от iced/wgpu/gpui)
│       ├── api.rs                # HTTP-клиент к vasyan-worker (системные правила прокси, репорт loudnessDb, лирика, CRUD плейлистов)
│       ├── innertube.rs          # Прямой YouTube Innertube (TVHTML5 OAuth при входе → VISIONOS → ANDROID_VR → IOS), sw.js_data visitorData, 1MB probe
│       ├── youtube_auth.rs       # YouTube TV OAuth 2.0 Device Code (динамический парсинг clientId/secret с youtube.com/tv, refresh в %APPDATA%\vasyan-rs\youtube_oauth.json)
│       ├── audio\                # Модульный аудио-стек: decoder.rs (общий probe_audio_bytes + SymphoniaSource), loudness.rs (BS.1770), output.rs (WASAPI/cpal), engine.rs (AudioEngine, idle recv без 200ms поллинга), streaming.rs (4-поточный googlevideo + HLS)
│       ├── cover.rs              # Платформо-независимая обработка обложек (320×320 CatmullRom + скругление, 48×48 box-blur, RGB-акцент/фон)
│       ├── lan_connect.rs        # LAN Connect (UDP discovery 45788 + WebSocket 45789, совместим с Android)
│       ├── models.rs             # Доменные модели треков/плейлистов/сессии/лирики
│       ├── storage.rs            # Сессия/громкость/платформа (%APPDATA%\vasyan-rs) и кэш аудио (%LOCALAPPDATA%\vasyan-rs\cache)
│       ├── usb_uac2.rs           # Парсер дескрипторов UAC2 и прямой Android `usbdevfs` isochronous-движок (Symphonia integer PCM, Feature Unit volume, async feedback)
│       ├── yandex_music.rs       # Стриминг через Яндекс Музыку по локальному OAuth-токену (`flac-mp4` lossless через `/get-file-info` + HMAC-SHA256, fallback на `aac`/`mp3`, строгое сопоставление записи)
│       ├── yt_dlp.rs             # Опциональный desktop fallback через yt-dlp (VASYAN_YT_DLP_PATH / рядом с exe / %APPDATA%\vasyan-rs\bin / PATH, Symphonia-совместимые m4a/aac/mp3, CREATE_NO_WINDOW)
│       └── logger.rs             # Логирование в %APPDATA%\vasyan-rs\debug.log и секцию «Дебаг-лог» в Настройках
├── crates\vasyan-gpui\           # Фронтенд на GPUI 0.2.2 поверх vasyan-core (с патчем vendor/gpui для DX11 backdrop_blur)
│   └── src\
│       ├── main.rs               # Точка входа, регистрация шрифтов Geist + IBM Plex Sans, окно с прозрачным titlebar
│       ├── runtime.rs            # Мост к Tokio-рантайму для async-вызовов vasyan-core
│       ├── playback.rs           # Резолв и воспроизведение треков (кэш, YouTube, SoundCloud relay)
│       ├── theme.rs              # Палитра «Atmospheric Monochrome Glass», шрифты (FONT_FAMILY=Geist, FONT_META=IBM Plex Sans) и конвертация RGBA → RenderImage
│       ├── icons.rs              # Встроенные векторные SVG-иконки (AssetSource)
│       ├── motion.rs             # Единые motion-токены (VasyanMotion), Spring1D, HoverMap (180Hz+ VSync), cubic-bezier(0.23,1,0.32,1), reduced_motion
│       ├── win32_window.rs       # Win32 FFI: перетаскивание окна (WM_NCLBUTTONDOWN/HTCAPTION) и toggle maximize/restore (IsZoomed/SW_RESTORE)
│       ├── smooth_scroll.rs      # Инерционный скролл колеса (VSync 180Hz+) + 1:1 тачпад + 3.5s cooldown автоскролла лирики
│       ├── input.rs              # Лёгкий SimpleInput (кириллица, маска пароля, Ctrl+V)
│       ├── app\                  # Модульный VasyanApp: mod.rs (состояние, VSync 180Hz+, Render), auth.rs (+ async cache_stats), cover_loader.rs (лимит 1000 обложек + budget preload), navigation.rs, queue.rs, playback.rs, search.rs, detail.rs, library.rs, lan_connect.rs
│       └── views\                # Модульные экраны и UI-примитивы (см. секцию «UI-кит vasyan-gpui»)
├── vendor\gpui\                  # Патченный gpui 0.2.2 (`[patch.crates-io]`): `gpui::backdrop_blur(tint, radius)` в Windows DX11 (`directx_renderer.rs` + `shaders.hlsl`) — 1/2-res Gaussian blur + чёткое оптическое преломление Liquid Glass по краю таблетки (`t_sharp` = `backbuffer_copy_srv` в `t2`, экспоненциальный профиль `OverShifted/LiquidGlass` от `quad_sdf`, RGB-дисперсия, направленный specular-блик и анти-бандинг шум); на macOS/Linux безопасный solid-tint fallback
└── src\
    ├── main.rs                   # Состояние приложения, горячие клавиши, безрамочное окно
    ├── player.rs                 # Управление очередью, воспроизведением, перемоткой и кэшем обложек
    ├── ui\                       # Дизайн-система «Atmospheric Monochrome Glass»
    │   ├── anim.rs               # UiAnimations: централизованный контроллер плавных hover/ambient/gradient/tab анимаций
    │   ├── theme.rs              # Токены VasyanColors/VasyanShapes, шрифты SF Pro, анимированные стили кнопок и стекла
    │   ├── icons.rs              # Встроенные SVG-иконки и логотип (vasyan-core::cover)
    │   ├── ambient.rs            # Тонкая обёртка iced над vasyan-core::cover
    │   └── components.rs         # atmospheric_backdrop, кастомный titlebar, cover_art, track_row
    └── views\                    # Модульные экраны (login, sidebar, home, search, library, queue, settings, player_bar, now_playing, queue_drawer, mini_player)
```

### Особенности `vasyan-desktop`
- **Сеть и YouTube.** На Windows и macOS API, visitorData, Innertube, проверка и загрузка Googlevideo используют один клиент reqwest с системными правилами прокси. Ошибка соединения не включает принудительный прямой IPv4. После изменения системных правил перезапустите приложение, чтобы клиент перечитал их.
- **Диагностика маршрута.** В строках `[route]` журнала `debug.log` сравните `stage=innertube` и `stage=googlevideo-probe`, `googlevideo-download` или `googlevideo-live`. Для каждой стадии видны политика, класс TCP-узла (`loopback`, `non-loopback`, `unknown`) и HTTP-статус либо категория ошибки. Адреса, URL, токены и visitorData в эти строки не попадают. Локальный узел означает соединение с локальной службой. Страна выхода VPN из этого не следует. Ответ HTTP 200 от Innertube может содержать отказ в воспроизведении, тогда запроса Googlevideo для этой публикации не будет.
- **Иконка и логотип:** `crates/vasyan-gpui/build.rs` через `rc.exe` вшивает мультиразмерную иконку `assets/logo.ico` (`1 ICON`) в бинарник и окно Windows, а логотип `assets/logo.png` в `step_frame_animations` плавно тонируется от серого под текущий `accent_rgb` (`theme::tint_grayscale_render_image` + `window.drop_image`).
- **Инерция скролла:** все `SmoothScroll` (включая `detail_scroll` на страницах исполнителя и альбома) тикаются в `VasyanApp::step_frame_animations` на VSync `on_next_frame`.
- **Аудиовывод (WASAPI) и потоковое декодирование:** `audio.rs` декодирует треки потоково по пакетам через `SymphoniaSource` (и потоково считает BS.1770 `loudnessDb` через `LoudnessAccumulator`, не держа весь несжатый PCM в RAM); поток вывода открывается через `rodio::cpal` напрямую с shared-mode буфером ~150 ms (`BufferSize::Fixed`, с fallback на `Default`) и повышением приоритета рендер-потока внутри callback (`SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL)` + MMCSS `"Pro Audio"`/`"Audio"` через `avrt.dll`), обходя баги `cpal 0.15.3`.
- **UI, анимации и кэш:** Дизайн «Atmospheric Monochrome Glass» (база `#0D0F14`, без рамок, плавно перетекающие акцент, фон и градиенты от обложки, SF Pro, кэшированные SVG-иконки, логотип `assets/logo.png`, бесшовное безрамочное окно с прозрачным `titlebar`, парящий узкий сайдбар `176px` и правая панель очереди поверх интерфейса, выровненная 4-колоночная сетка миксов с hover Play, экран «Сейчас играет» с плавным раскрытием, переключением треков, LRC-лирикой `/v1/me/lyrics/search`, плавным переходом и автоскроллом строк, сворачиваемый поверх всех окон мини-плеер `390×156`, GPU-рендер `wgpu` с fallback на `tiny-skia`; на Windows по умолчанию выставляются `WGPU_BACKEND=gl` и `WGPU_POWER_PREF=low`, чтобы не грузить дискретную GPU и избежать ~500 МБ аллокаций Intel DX12). Все hover-, градиент-, скролл- и цветовые переходы централизованы в `UiAnimations` (`src/ui/anim.rs`, vsync `iced::window::frames()` только пока есть активные анимации), а `PlaySource` избавляет `view()` от клонирования `Vec<Track>` на каждый кадр. Поддерживается локальный кэш аудио (лимит 512 MB), очередь с перемешиванием/повтором и измерение громкости.
- Бинарник release-сборки: `vasyan-desktop/target/release/vasyan.exe` (для быстрых итераций по UI настроен `[profile.dev]` с `debug = "line-tables-only"` и `opt-level = 2` для зависимостей: `cargo run` собирается за ~5 сек).

### Вход, регистрация и стабильность подключения (#3)

В GPUI кнопка «Регистрация» открывает форму создания аккаунта. Для имени подходят 3–24 латинские буквы, цифры и знак подчёркивания. Минимальная длина пароля — 6 символов. По умолчанию профиль публичный.

В `vasyan-desktop/crates/vasyan-core/src/api/auth.rs` и `api.rs`:
- Таймауты увеличены (`connect_timeout = 10s`, `timeout = 20s`, `tcp_keepalive = 30s`).
- `send_resilient` повторяет запрос после сетевой ошибки один раз на том же клиенте через 350 мс.
- Регистрация отправляется один раз. После таймаута аккаунт мог уже создаться.
- Ошибки классифицируются на `DNS`, `TLS/DPI`, `Timeout`, `Proxy`, `Offline` с понятными русскими сообщениями. При неоднозначной ошибке регистрации появляется кнопка **«Попробовать войти»** (переключает в режим входа с сохранением введённых полей).
- В `login.rs` и `settings.rs` добавлена кнопка **«Проверить связь» / «Диагностика подключения»** (`api.run_network_diagnostics()`): проверяет DNS, API сервера, YouTube и SoundCloud relay без передачи паролей, токенов и личных данных.

### Ползунки (#2), запуск треков (#4), типографика (#5) и поиск (#9)

- **`GlassSlider` (`views/slider.rs`, `views/player_bar.rs`, `app/navigation.rs`, `app/mod.rs`):** capture-фаза `window.on_mouse_event` для `MouseMoveEvent`/`MouseUpEvent` гарантирует перетаскивание за пределами полоски; расширенная hit-область (`26px`), сброс drag при потере фокуса окна (`observe_window_activation`), отпускание ЛКМ вне окна, регулировка громкости колёсиком мыши и клик mute/unmute. Перемотка показывает превью и выполняет один `seek_to` при отпускании с сохранением паузы (`play_from_source_with_autoplay`).
- **Ускорение старта и предзагрузка (`playback.rs`, `audio/engine.rs`, `audio/streaming.rs`, `app/playback.rs`):**
  - Замеры этапов (`cache_ms`, `resolve_ms`, `play_ms`, `total_ms`) пишутся в `[perf]` лог; последний `startup_ms` отображается в Настройках.
  - Измерение громкости BS.1770 вынесено в фоновую задачу (`spawn_background_loudness_report`) **после** возврата `PlayTrackOutcome`, поэтому `startup_ms` и `play_ms` измеряют только время до старта звука и не задерживают UI/предзагрузку.
  - В автоматическом режиме запасной источник получает запрос через 160 мс ожидания основного, при явном приоритете через 350 мс. Ошибка основного запускает второй запрос сразу. Плеер берёт первый успешный результат.
  - **Устойчивость fallback (SoundCloud + `yt-dlp` + Яндекс Музыка):** при выборе приоритета `Яндекс Музыка` (`PlatformPriority::Yandex`, если подключён локальный OAuth-токен в `yandex_oauth.json`) `StreamResolver` сначала ищет точное совпадение в Яндекс Музыке и запрашивает lossless `flac-mp4` (`/get-file-info` с HMAC-SHA256, fallback `aac`/`mp3`); при промахе падает в стандартную гонку YouTube/SoundCloud. При `403`/`Forbidden` от YouTube/GoogleVideo `StreamResolver` включает `mark_prefer_relay()` на 5 минут. `VasyanApi::resolve_stream` для YouTube-ID сначала пробует точный матч каталога SoundCloud, а при промахе падает на воркерский `/v1/stream/resolve` (с проверкой закреплённого `sc:*` и длительности). Если при активном воспроизведении или восстановлении перемотки падают и Innertube, и SoundCloud relay (либо первичный резолв), `vasyan-gpui` использует опциональный `yt-dlp` (`vasyan-core/src/yt_dlp.rs`, только `m4a`/`mp4a`/`mp3` для совместимости с Symphonia, без всплывающего окна консоли на Windows и без вызова на hover pre-resolve). При явном приоритете `YouTube` `yt-dlp` пробуется до SoundCloud relay.
  - `schedule_prefetch_upcoming` готовит две позиции независимо. Для ближайшего трека плеер кэширует прогрессивное аудио или сохраняет адрес HLS. Для второго через 750 мс запрашивает только адрес потока. При изменении очереди отменяет устаревшие задачи. При повторе одного трека подготовку очереди отключает.
  - `FadeInSource` (120 мс ease-out) обеспечивает мягкий переход без щелчков (опция «Плавный переход между треками» в Настройках).
  - **Ускорение старта YouTube (первый чанк + без лишнего probe + прогрев):**
    - `StreamResolver::resolve_for_playback` (`stream_resolver.rs`) и `innertube::resolve_youtube_audio_with_probe` пропускают дублирующий `1 KiB` probe к `googlevideo.com`, так как сама загрузка сразу проверяет URL и при `403` запускает сброс `visitorData` + ротацию профиля (`−250…450 мс`).
    - `ProgressiveBuffer` / `ProgressiveReader` (`audio/decoder.rs`) + `start_progressive_live_download` (`audio/streaming.rs`): когда текущая сессия `visitorData` уже подтверждена (`VISITOR_HEALTHY = true`), `googlevideo` стримится по одному keep-alive соединению с 1 быстрым повтором при транзитной ошибке отправки запроса (`80 ms` backoff) и передаёт данные декодеру после 32–64 КиБ. При скорости загрузки от двух средних битрейтов берётся примерно секунда данных в этих пределах. При неизвестной длительности или медленной загрузке сохраняется порог 64 КиБ. Для более короткого файла достаточно его полного размера. На старте с `offset = 0` до EOF `ProgressiveReader::is_seekable()` возвращает `false`, чтобы `symphonia-format-isomp4` останавливал сканирование атомов сразу после `moov`/`sidx`, а не ждал весь файл; при перемотке (`target_ms > 0`) используется отдельный `AudioEngine::track_gen` (чтобы `seek_to` не отменял фоновую докачку live-потока), а после завершения загрузки `open_progressive` переключается на `complete_bytes()` через `Cursor<SharedBytes>`. По завершении файл сохраняется в кэш и измеряется BS.1770. На холодной сессии или сразу после `403` используется fail-fast порядок `chunk #2 -> chunk #1` (`ordered_chunk_ranges`).
    - При запуске приложения `VasyanApp::new` фоново прогревает `visitorData` и TLS-соединение (`innertube::prefetch_visitor_data`), а строки треков в `views/components.rs` делают `pre_resolve_track` без probe по `mouse_down` и с дебаунсом `150 ms` по `hover` (`playback.rs`).
    - Для HLS-плейлиста `play.m3u8` добавлен 1 быстрый повтор (`120 ms` backoff) при транзитных `502`/`503`/`504` или ошибке отправки запроса (`audio/streaming.rs`).
    - **Инвалидация устаревших YouTube URL и авто-восстановление при `403` на перемотке:** `innertube::visitor_generation()` сбрасывает закешированные YouTube-ссылки в `StreamResolver::get_cached` при каждом `invalidate_visitor_data()`, а `deprioritize_profile_for_url()` меняет sticky-профиль только если `403` пришёл от текущего предпочтительного профиля (устаревший `ANDROID_VR` URL не сбивает рабочий `VISIONOS`). В `app/playback.rs` `seek_to` при `403` на `ProgressiveLive` автоматически пере-резолвит поток через `playback::recover_and_seek` и перематывает на нужную позицию, а при любой неисправимой ошибке не переключает UI на ложную «паузу».
  - **Переключатель сервера в Настройках (`views/settings.rs`, `storage.rs`, `api.rs`):** карточка «Сервер и прокси» переключает на лету (без перезапуска) между `Обычный (Cloudflare)` (`vasyan-worker.vasyan.workers.dev`, обложки напрямую) и `Railway (прокси)` (`vasyan-worker-production.up.railway.app`, обложки через `/v1/cover?u=...` и SoundCloud-релей через Railway; YouTube напрямую с fallback на Railway). Выбор сохраняется в `use_railway_server`.
  - **Профили YouTube.** Innertube начинает с последнего успешного профиля. При отказе или задержке от 700 мс параллельно проверяет остальные профили (VISIONOS, ANDROID_VR, IOS) на том же клиенте. После первого успеха остальные задачи отменяются.
- **Типографика и контраст (`theme.rs`, `views/*`):** единая шкала размеров (`TEXT_HERO = 26`, `TEXT_TITLE = 22`, `TEXT_SECTION = 18`, `TEXT_SUBTITLE = 15`, `TEXT_BODY = 14`, `TEXT_SECONDARY = 12.5`, `TEXT_CAPTION = 11.5`) и интерлиньяжа (`LEADING_TIGHT = 1.22`, `LEADING_NORMAL = 1.40`), усиленный контраст `text_secondary` (`0xDCE1EC @ 0.78`) и `text_muted` (`0xB4BCCE @ 0.64`) на базе `#0D0F14` для читаемости кириллицы/латиницы на 100–200% DPI (`Geist` для заголовков, `IBM Plex Sans` для метаданных).
- **Экран воспроизведения и мини-плеер (#6):**
  - **Контрастные ambient-цвета (`vasyan-core/src/cover.rs`):** `relative_luminance` и `clamp_hsl_luminance` удерживают яркость `backdrop_rgb` в `[0.015, 0.060]` и `accent_rgb` в `[0.38, 0.78]` (плюс исправлена передача hue для монохромных обложек — `220/360`), а поверх размытой обложки в `app/mod.rs` и `mini_player.rs` лежит контрастный scrim.
  - **Унифицированные иконки и press-отклик (`icons.rs`, `icon_button.rs`, `button.rs`):** единый `stroke-width="1.8"` (`WIN_*` — `1.75`, `CHECK` — `2.2`), новые иконки `MINI_PLAYER`, `EXPAND`, `FULLSCREEN`, `FULLSCREEN_EXIT`; единый `VasyanApp::set_pressed` с плавным тактильным сжатием и активным кольцом.
  - **Тултип времени и бегущая строка (`views/slider.rs`, `views/marquee.rs`):** `GlassSlider::time_tooltip` показывает точное время под курсором через общую `seek_ms_from_ratio` (1:1 с позицией перемотки) и рисует контрастный ползунок с ореолом; `MarqueeText` плавно крутит длинные названия по кругу (пауза `1.8 s`, скорость `32 px/s`, 0 кадров когда текст влезает или при `reduced_motion`) без сдвига кнопок плеера.
  - **Мини-плеер и полный экран (`views/mini_player.rs`, `views/now_playing.rs`, `views/titlebar.rs`, `win32_window.rs`):** `window_min_size` снижен до `360×168`; кнопка/режим мини-плеера переключает окно в компактный `400×176` поверх всех окон (`HWND_TOPMOST` через `SetWindowPos`, с автоматическим выходом из maximized/fullscreen и возвратом прошлого размера), также включается автоматически при узком окне `< 620×300`. Полноэкранный режим (`F11` и кнопка в `Titlebar`/`NowPlaying`, `Escape` для выхода) адаптивно увеличивает обложку и колонку `NowPlaying`.
- **Поиск и прямые ссылки (`vasyan-worker/src/catalog.ts`, `streamProxy.ts`, `stream_resolver.rs`):** `/v1/catalog/search` объединяет выдачу YouTube Music, SoundCloud и Spotify, ранжирует по исполнителю/названию/варианту записи (проверка маркеров `cover`/`remix`/`slowed`/`live` выполняется **по границам слов**, чтобы `Alive`/`Oliver`/`Discover` не штрафовались), дедуплицирует с учётом длительности (`±12 s`) и поддерживает прямые ссылки SoundCloud (`soundcloud.com`, `on.soundcloud.com`), YouTube (`youtube.com`, `youtu.be` — строгое совпадение `videoId === ytId`) и Spotify (`open.spotify.com`). Недоступные записи возвращают явную ошибку `TRACK_UNAVAILABLE` без автоматической подмены; для `sc:<id>` релей больше не подменяет трек другим аплоадом.
- **Проверка записи при воспроизведении.** При переходе с YouTube на SoundCloud клиент сверяет название, основного исполнителя и длительность с каталогом, затем запрашивает точный ID. Ремикс с тем же хронометражем и отличающимся названием отбрасывается. Без подтверждения запись пропускается. Если исходная публикация YouTube недоступна в регионе или её длительность расходится с каталогом больше чем на 5 секунд, клиент ищет в YouTube Music ту же песню с другим ID. Должны совпасть название, основной исполнитель и длительность с допуском в 5 секунд. Совпадение альбома повышает приоритет. Проверка длительности также выполняется после открытия файла декодером и по длительности сегментов HLS перед запуском. Если оба источника недоступны, GPUI показывает «Недоступно», а в журнале сохраняются ошибки обоих источников.
- **Аудиокэш.** Для ID YouTube используется префикс `recording-v3-`, чтобы не переиспользовать прежние подмены. Для других ID сохраняется `recording-v2-`. Старые файлы вытесняются по мере заполнения кэша.
- **Совместимость с предыдущим Worker.** Если ответ релея ещё не содержит `recordingId` или старый Worker вернул `502 STREAM_UNAVAILABLE` с `sc:0-results` либо `sc:no-playable-in-*`, Windows сверяет название, исполнителя и длительность с каталогом SoundCloud. После сверки клиент запрашивает выбранную публикацию по её `sc:<id>` и проверяет, что ссылка закреплена за этим ID. При современном `sc:matching-recording-unavailable` повторный запрос к SoundCloud пропускается. Прямая ссылка SoundCloud сразу открывается по точному ID.

[Windows CI](../.github/workflows/windows.yml) при изменениях настольного клиента в `main`, в запросах на слияние и при ручном запуске проверяет ядро и собирает `vasyan-gpui.exe` для Windows x64. Артефакт содержит EXE, ZIP и SHA-256. Перед выпуском проверьте создание профиля, повторный вход, ошибки занятого имени и неверного пароля.

### UI-кит `vasyan-gpui` (`crates/vasyan-gpui/src/views/`)
Все экраны и оверлеи строятся только из единых UI-примитивов (новые элементы оформлять через них, не дублируя стили локально):
- **Кнопки (`button.rs`):** `GlassButton::new(id, label).icon(..).when_icon(..).variant(Glass|Selected|Primary).size(Xs|Sm|Md|Lg).full_width().frosted(..).render(app, cx, on_click)`. Ключ ховера считается из `id`.
- **Поверхности (`surface.rs`):** `GlassSurface::liquid(radius)` (`backdrop_blur`, градиент под цвет обложки, верхний блик, рамка, тень, `.occlude(id)`, `.bottom_reflection()`), `GlassSurface::card(radius)` (hero-карточки), `GlassSurface::settings_card(radius)` (настройки, вход).
- **Иконочные кнопки (`icon_button.rs`):** `IconButton::new(id, icon).size(..).icon_size(..).variant(Ghost|Subtle|Tinted|SolidPrimary|SolidAccent)` с опциями `.stop_propagation()`, `.indicator_dot(..)`, `.corner_dot(..)`, `.pop_anim(..)`, `.render_with_icon(...)`.
- **Ползунки (`slider.rs`):** `GlassSlider::new(id, value, bounds_cell).dragging(..).width(..).thumb_size(..).time_tooltip(..).on_scroll_wheel(..)` для `seek-bar` и `volume-bar` (capture-фаза перетаскивания в `app/mod.rs`).
- **Бегущая строка (`marquee.rs`):** `MarqueeText::new(text, font_size, color).font_family(..).font_weight(..).line_height(..).render(app, cx)` — VSync-прокрутка только при переполнении и выключенном `reduced_motion`.
- **Мини-плеер (`mini_player.rs`):** `mini_player::render(app, cx)` — компактное плавающее окно `400×176` поверх всех окон с обложкой, marquee, лайком, транспортом и `GlassSlider`.
- **Медиа-карточки (`media_card.rs`):** `MediaCard::new(id, title).subtitle(..).cover(..).cover_full_w(..).width(..).center_text().overlay(..)` для миксов, альбомов, синглов и артистов.
- **Бейджи и статусы (`badge.rs`):** `Badge::source(label, pill)`, `Badge::verified(size)`, `StatusDot::new(active, size)`.
- **Инфоблоки и заголовки (`feedback.rs`):** `AlertBanner::error(msg)`, `StatusMessage::muted|compact(msg)`, `SectionHeader::new(title).icon(..).size(Sm|Lg|Xl).right_opt(..)`.
- **Полоса окна (`titlebar.rs`):** `Titlebar::render(app, drag_id, window, cx)` с областью перетаскивания и системными кнопками.
- **Строки треков, списки, обложки, меню и заголовки (`components.rs`, `context_menu.rs`, `scroll_area.rs`):** `render_track_row` (ПКМ-меню: «Играть следующим», «В очередь», «В плейлист», «Удалить из плейлиста», «К артисту/альбому»), `virtual_track_list` (`gpui::uniform_list` для «Медиатеки», плейлистов и `queue_drawer`), `CoverImage`, `BackHeader`, `smooth_scroll_container`.

### Синхронизация текста (#7)

- Для поиска текста GPUI использует длительность из декодера или сумму сегментов HLS. Пока она неизвестна, подставляется длительность из каталога. Если после старта аудио значение изменилось, запрос повторяется. Номер запроса защищает от запоздавших ответов, включая переход A → B → A.
- Правый клик по синхронизированному тексту открывает меню. «На 250 мс раньше» и «На 250 мс позже» можно нажать несколько раз подряд. «Сбросить» возвращает исходное время. Esc закрывает меню. Для текста без меток меню недоступно. Локальный файл `lyrics_offsets.json` хранит сдвиги по ID трека в пределах ±60 с.
- В заголовке окна оставлены только сворачивание, разворачивание или восстановление и закрытие. Кнопки мини-плеера и полноэкранного режима находятся в нижней панели. F11 переключает полноэкранный режим.
- Синхронизация строки и слова использует позицию аудио, сдвиг и опережение 120 мс. При клике из метки вычитается пользовательский сдвиг. Строка центрируется после пересчёта разметки, в том числе на паузе. Учитываются reduced motion и 3,5 с ручной прокрутки.
- `vasyan-core/src/lyrics.rs` разбирает LRC и метки слов вида `<mm:ss.xx>`. Текст без меток остаётся статичным. Для проверки на Windows нужны пауза, клик, перемотка до первой строки, повторное открытие и смена записи. Сравнить разные версии одной песни после перезапуска клиента.

### Моя волна (#8)

На Mac с версии 0.3.5 [обложки на главной](MACOS.md#моя-волна) отражают историю запусков и текущую очередь. При перестановке треков обновляются соседние позиции. [Таймер сна](MACOS.md#таймер-сна) сохраняет очередь и отменяет ожидающий автозапуск.

- В настройках «Моя волна» доступны «Больше знакомого», «Баланс» и «Больше открытий». Сохранённое значение `wave_exploration` передаётся при следующем запросе. При ошибке на главной появляется «Повторить». Повтор запроса на пополнение не перезапускает текущую песню.
- GPUI открывает сессию прослушивания после успешного старта аудио. Время считается по разнице позиций без перемоток. Прогресс отправляется через каждые 30 с прослушивания, при паузе и завершении. Для новой записи используется новый `listeningSessionId`. При выходе из аккаунта очереди и история исключений очищаются.
- Повторный запуск и пополнение используют `excludeIds`. Следующая порция запрашивается, когда впереди осталось не более пяти треков. После добавления запускается предзагрузка аудио. Поздние ответы от старой очереди игнорируются.
- `skip` означает ручную смену до 30 с и до половины трека. Остальные неполные прослушивания сохраняются как `progress`. Порог дослушивания составляет 90%. Повтор и естественный конец после перемотки не считаются пропуском.
- Если во время пополнения закончилась последняя песня, после ответа или успешного повтора запускается первая новая. Пауза, перемотка и смена очереди отменяют ожидание автозапуска.

### Отрисовка и прокрутка (#10)

- На нижней панели только воспроизведение и пауза имеют круглую заливку. Остальные кнопки используют `IconButtonVariant::Plain` без фона и обводки, включая полноэкранный режим. Активные режимы обозначены цветом иконки.
- В заголовке Windows остаются кнопки сворачивания, разворачивания и закрытия. Мини-плеер и полноэкранный режим находятся на панели воспроизведения. При ширине окна меньше 800 логических пикселей сокращаются отступы и длина регулятора громкости, меньше 680 скрывается процент громкости. Кнопки сохраняют свой размер.
- Главная и поиск используют `virtual_track_grid` на базе GPUI `uniform_list`. Внешняя область прокручивает шапку и треки вместе. Переменная высота шапки измеряется после разметки. Внутренний список ограничен видимыми строками с запасом до шести строк с каждой стороны, шаг строки 66 логических пикселей. Заглушки главной повторяют число колонок. При поиске по прямой ссылке пропускаются заглушки артистов и альбомов.
- Лайки, список плейлистов и содержимое открытого плейлиста имеют независимые позиции. У каждой страницы в стеке альбомов и артистов свой дескриптор прокрутки. Данные страницы разделяются через `Arc`.
- Декодирование и перестановка цветовых каналов обложек идут в фоновом потоке. Лимит в 256 пар изображений 320×320 и 48×48 ограничивает объём пикселей примерно 102 МиБ. При вытеснении GPUI освобождает обе текстуры. Запись настроек объединяется за 150 мс.

### Обновления Windows и macOS

Для Mac с 0.3.3 используется общий интерфейс и отдельная [установка пакета macOS](MACOS.md). Ниже описана упаковка Windows.

GPUI проверяет GitHub Releases в фоне при запуске. В «Настройки → Обновления» доступны ручная проверка и выбор канала. «Стабильный» исключает черновики, предварительные выпуски GitHub и версии с суффиксом SemVer. «Бета» принимает также предварительные выпуски. Кнопка «Позже» скрывает предложение этой версии при старте. Ручная проверка покажет его снова. Поля `update_channel` и `dismissed_version` сохраняются в настройках.

**Как подготовить выпуск**

1. Увеличить версию в `crates/vasyan-gpui/Cargo.toml`. Тег `win-v<версия>` должен ей соответствовать. Сравнение идёт с версией, встроенной в EXE. Для перехода со старого клиента без механизма обновления нужно один раз установить сборку с ним.
2. Опубликовать в `Kotumbaa/vasyan` пакет `Vasyan-<версия>-win-x64.zip` или `Vasyan-<версия>-win-arm64.zip`. В корне ZIP должен лежать только `vasyan-gpui.exe`. Поддерживаются также EXE с архитектурой в имени. Пределы для загрузки и распакованного EXE составляют по 128 МиБ.
3. Проверить наличие `digest` SHA-256 в метаданных GitHub. При его отсутствии нужен `SHA256SUMS.txt`, `SHA256SUMS` или `<имя пакета>.sha256`. Источник доверия — официальный репозиторий и HTTPS. Независимая подпись издателя не проверяется.

**Установка и восстановление**

Загрузка начинается после нажатия «Обновить». Клиент проверяет SHA-256 в памяти до распаковки, затем CRC, структуру архива и архитектуру EXE. Файлы для установки создаются в отдельной папке внутри `%LOCALAPPDATA%\vasyan-rs\updates`. Встроенный помощник Windows PowerShell проверяет возможность записи рядом с исходным EXE до завершения приложения. После выхода плеера он повторно проверяет файл и вызывает `File.Replace` с резервной копией. При сбое запуска или отсутствии отвечающего окна за 30 секунд помощник восстанавливает прежний EXE. Если восстановление блокирует сама файловая система, резервная копия остаётся рядом с EXE под именем `<имя EXE>.<идентификатор>.bak`. Установщик не заменяет профиль, настройки, сессию или аудиокеш.

**Проверки из `vasyan-desktop`**

- `cargo test --release -p vasyan-core --lib updater` и `cargo test --release -p vasyan-gpui --bins updates` проверяют выбор пакета, целостность, обрыв HTTP, настройки и уведомления.
- `cargo test --release -p vasyan-core --lib live_github_package_verifies -- --ignored --nocapture` скачивает реальный пакет и проверяет его без запуска.
- `cargo test --release -p vasyan-core --lib replacement_and_rollback -- --ignored --nocapture` проверяет установку и откат во временной папке на Windows x64. Требуются интерактивный рабочий стол, Windows PowerShell и компилятор .NET Framework 4.x.

### Исполнители SoundCloud в 0.3.4

Карточка `sc:user:…` показывает источник и треки профиля. При ошибке сервера клиент запрашивает треки через поиск SoundCloud и добавляет известные ему записи из поиска, лайков, плейлиста, очереди и популярных. Исполнители сопоставляются по ID. Неполная карточка не кэшируется, поэтому при повторном открытии клиент снова запрашивает профиль.

## Диагностика запуска

Команда из корня проекта для macOS

```sh
python3 tools/startup_stats.py "$HOME/Library/Application Support/vasyan-rs/debug.log"
```

Строки `[startup]` показывают время от выбора позиции до чтения первого сэмпла движком. Аппаратная задержка вывода сюда не входит. Поле `ready_ms` измеряется при получении результата плеером и может оказаться больше `total_ms`, если вывод уже начался. Поле `resolve_ms` показывает время первого запроса источника. Повторные попытки входят в общее время. Метка `preparedURL` означает, что при запуске в памяти был адрес потока. Метка `local` обозначает чтение из файлового кэша. Переходы с перекрытием отмечены отдельно.

Медиана и p95 учитывают только успешные запуски. Доля успехов равна числу подтверждённых стартов, делённому на сумму стартов и ошибок. Отмены и случаи без подтверждения за 12 секунд выводятся отдельно. Для сравнения сборок сохраняйте отдельный журнал каждой версии. Старые строки `[perf]` отражают другую стадию и пропускаются.
