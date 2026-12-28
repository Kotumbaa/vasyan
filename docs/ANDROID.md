# `vasyan-android` — Android-клиент (Kotlin + Jetpack Compose + Media3)

`applicationId = "app.vasyan.android"`, `minSdk = 26`, `targetSdk = 35`.

## Структура `vasyan-android/`

```text
vasyan-android\
├── core\
│   ├── model\                    # ApiError, Auth, Catalog, Cover, History, Leaderboards, Lyrics, Playlists, Pow, Recommendations, Track, Users
│   ├── crypto\                   # Argon2id, ProofOfWorkSolver, WasmRequestSigner
│   ├── lyrics\                   # LyricsModels, LyricsParser, SseEventParser
│   └── network\                  # VasyanApiClient, InnertubeClient, HumanCheck, SessionStorage
└── app\src\main\java\app\vasyan\android\
    ├── VasyanApplication.kt       # Инициализация Application и ImageLoader
    ├── AppContainer.kt           # DI-контейнер (API, PlayerController, LanConnectManager, DownloadManager, TrackLoudnessStore, PlaybackPreferencesStore)
    ├── MainActivity.kt           # Single-activity хост, edge-to-edge, onStart/onStop -> setUiForeground
    ├── data\EncryptedSessionStorage.kt
    ├── playback\
    │   ├── VasyanPlaybackService.kt          # Foreground MediaSessionService (Media3)
    │   ├── PlayerController.kt              # Очередь, RepeatMode, воспроизведение, Local/Remote, Моя волна (оркестратор)
    │   ├── StreamResolver.kt                # Резолв стрима: гонка YT vs Relay 600 ms, LRU-кэш (50), preferRelay на 5 мин
    │   ├── LyricsController.kt              # SSE-лирика + fallback searchLyrics, отмена при уходе в фон
    │   ├── LanConnectManager.kt             # UDP discovery (45788) + WS клиент (45789)
    │   ├── RemoteMediaPlayer.kt             # Прокси Media3 Player для уведомления/громкости в LAN Remote режиме
    │   ├── LocalFirstDataSource.kt          # Чтение из SimpleCache (512 MB) / офлайн-загрузок с fallback в сеть
    │   ├── ChunkedGoogleVideoDataSource.kt  # 4-поточная чанковая загрузка с адаптивным размером чанка
    │   ├── TrackDownloadManager.kt          # Фоновая загрузка треков для офлайна
    │   ├── TrackLoudnessStore.kt            # Дисковый LRU-кэш громкости (filesDir/loudness_cache.json, 2000 треков)
    │   ├── AudioLoudnessAnalyzer.kt         # Измерение LUFS (MediaExtractor + MediaCodec + ITU-R BS.1770)
    │   ├── UsbBitPerfectManager.kt          # Android 14+ MIXER_BEHAVIOR_BIT_PERFECT для USB-ЦАП и диагностика форматов
    │   ├── UsbUac2Controller.kt             # Прямой userspace UAC2-драйвер поверх UsbManager + Rust VasyanUsbAudioEngine (обход AudioFlinger One UI)
    │   ├── UsbUac2MediaPlayer.kt            # Media3 SimpleBasePlayer (PLAYBACK_TYPE_REMOTE) для качелек громкости, шторки и экрана блокировки при UAC2
    │   └── PlaybackPreferencesStore.kt      # Настройки приоритета, предпочитаемой платформы и USB Bit-Perfect / UAC2
    └── ui\
        ├── VasyanApp.kt                      # Навигация (3 вложенных графа), единый LocalAppHazeState, Top/Bottom Blur
        ├── theme\                           # Color.kt, Shape.kt, Motion.kt, Type.kt, Theme.kt
        ├── components\                      # CoverAmbientExtractor, VasyanComponents, TrackActionSheet, TrackRow, HumanCheckDialog
        ├── home\                            # HomeScreen.kt, HomeViewModel.kt ("vasyan", миксы, Моя волна, тренды)
        ├── search\                          # SearchScreen.kt, SearchViewModel.kt
        ├── library\                         # LibraryScreen.kt, LibraryViewModel.kt (+ настройки источника)
        ├── playlist\                        # PlaylistDetailScreen.kt, PlaylistDetailViewModel.kt
        ├── artist\                          # ArtistScreen.kt, ArtistViewModel.kt
        ├── player\                          # NowPlayingScreen.kt, NowPlayingLyrics.kt, NowPlayingWidgets.kt (MinimalScrubber, LanConnectPill, sheetDismissDrag), MiniPlayerBar.kt
        └── login\                           # LoginScreen.kt, LoginViewModel.kt (вход + регистрация + импорт токена)
```

## Стриминг, кэш, громкость и фон
- **Быстрый fallback и гонка (`StreamResolver.kt` + `InnertubeClient.kt`):**
  - `InnertubeClient.resolveAudioStream` не блокируется на `sw.js_data` (запрашивает её только при `LOGIN_REQUIRED` или с таймаутом `3s`, синхронизировано через `visitorDataMutex`) и не делает лишний `assertStreamReachable`.
  - Приоритет источника задаётся в `PlaybackPreferencesStore` (диалог в `LibraryScreen`): при выключенном приоритете работает гонка `600 ms` + `select` между YouTube и Worker relay (`apiClient.resolveStream()`), с запоминанием `preferRelayUntilMs` на 5 минут.
  - Следующий трек очереди предзагружается в LRU `streamCache` (`MAX_STREAM_CACHE_ENTRIES = 50`) через `1s` после старта текущего.
  - При смене сети (4G ↔ Wi-Fi) `onPlayerError` и `playIndex` автоматически повторяют резолв/воспроизведение с текущей позиции `positionMs` до 3 раз (`1.5s * attempt`).
- **Общее Rust-ядро (`vasyan-core` + `vasyan-ffi` через UniFFI):**
  - `VasyanApplication.onCreate()` инициализирует [`RustCoreBridge`](../vasyan-android/app/src/main/java/app/vasyan/android/core/RustCoreBridge.kt) (`libvasyan_ffi.so`, пакет `vasyan.core.ffi`) с `dataDir = context.filesDir`.
  - `VasyanApiClient` маршрутизирует все REST-запросы к Worker (поиск, каталог, библиотека, лайки, плейлисты, «Моя волна», авторизация, лирика, relay) через Rust `VasyanApiClient` (`reqwest` + `rustls-tls` + HTTP/2 + direct-IPv4 fallback) посредством `RawHttpExecutor`.
  - `StreamResolver` делегирует резолв потоков в общий Rust `VasyanStreamResolver` (`vasyan-core::stream_resolver` — LRU-кэш, приоритет платформ включая `Яндекс Музыка` / `PlatformPriority::Yandex`, подбор `sp:*` в YouTube Music с фильтрацией remix/cover/slowed/live, `TVHTML5` OAuth и 600 ms гонка YT vs Relay), `PlayerController` синхронизирует очередь/«Мою волну»/режим повтора с `VasyanPlaybackCore`, а `TrackDownloadManager` качает (поддерживая `Яндекс` FLAC `flac-mp4` при включённом приоритете и токене) и замеряет громкость через `vasyan-core::download` (HLS `#EXT-X-MAP` fMP4 + чанки googlevideo + Symphonia). В `vasyan-ffi` также экспортированы `VasyanLanConnect` (`lan_connect.rs`) и `yandex_music_*` (`yandex_music.rs`). В `PlaybackSettingsDialog` добавлены подключение Яндекс Музыки по локальному OAuth-токену (только как источник стриминга `ЯМ`, токен хранится в `filesDir/vasyan-rs/yandex_oauth.json`) и вход в YouTube TV OAuth (`google.com/device`) через `RustCoreBridge`.
  - Сборка `.so` и генерация Kotlin + Swift (iOS) биндингов: `vasyan-desktop\scripts\build-android-ffi.ps1` (`cargo ndk -t arm64-v8a -P 26` + `uniffi-bindgen` → `vasyan-android\app\src\main\java\vasyan\core\ffi\` и `vasyan-desktop\bindings\swift\`).
- **Адаптивные чанки и офлайн:**
  - `ChunkedGoogleVideoDataSource` меняет размер чанка по запасу буфера впереди: `64 KB` → `128 KB` → `256 KB` → `512 KB` → `1 MB` → `2 MB`.
  - `TrackDownloadManager` поддерживает `sp:*`/`sc:*` через Worker relay + `downloadHls()` (включая `#EXT-X-MAP:URI="..."` init-сегмент для fMP4 и автоочистку битых `styp`-файлов без заголовка при старте), сериализует удаление под `downloadSemaphore`, а `redownloadAll()` перекачивает все офлайн-треки.
  - **Автосохранение лайкнутых треков из `SimpleCache` (`TrackDownloadManager.promoteFromCacheIfAvailable`):** если трек находится в «Понравившемся» и полностью закеширован в `SimpleCache` (непрерывное покрытие `[0, contentLength)`), он атомарно копируется в постоянные загрузки `filesDir/downloads/<id>.audio` без повторного скачивания из сети (с замером громкости BS.1770). Срабатывает при нажатии лайка (`AppContainer.toggleLike`), при загрузке списка лайков (`LibraryViewModel.refresh`), а также автоматически по `Cache.Listener.onSpanAdded` и при переходе трека в `VasyanPlaybackService`.
  - `VasyanPlaybackService` использует `bufferForPlaybackMs = 250 ms` и освобождает `chunkedDataSourceFactory` в `onDestroy()`.
- **Нормализация громкости и USB Bit-Perfect:**
  - Статическая нормализация на уровне трека через `player.volume` (`10^(-loudnessDb/20)` в `[0.25, 1.0]`, либо `0.90f` при отсутствии `loudnessDb`), без real-time DSP (`LoudnessEnhancer` / `DynamicsProcessing`), чтобы не искажать динамику. При активном `UsbBitPerfectManager` (`MIXER_BEHAVIOR_BIT_PERFECT` на Android 14+) `player.volume` автоматически ставится в `1.0f` (честный unity gain).
  - `UsbBitPerfectManager` отслеживает подключение USB-ЦАП (`AudioDeviceCallback` + `UsbManager` VID:PID), запрашивает `getSupportedMixerAttributes()` / `setPreferredMixerAttributes()` под частоту/битность текущего трека и пишет диагностику в Logcat (`UsbBitPerfect`). На Galaxy S23 One UI для FiiO KA3 `bitPerfect=0`, поэтому добавлен прямой **userspace UAC2-движок**:
  - `UsbUac2Controller` + Rust `VasyanUsbAudioEngine` (`vasyan-core/src/usb_uac2.rs`): запрашивает разрешение `UsbManager`, захватывает Audio Control/Streaming интерфейсы (`claimInterface(..., true)`), декодирует поток напрямую через Symphonia в MSB-aligned `i32` PCM (без float-преобразования для целочисленных форматов) и отправляет пакеты по `usbdevfs` isochronous OUT с async feedback IN, переключением `Clock Source` только при смене частоты/alt-setting и аппаратной громкостью через `Feature Unit`. Загрузка потоков идёт через атомарный staging (`uac2_staging_*.audio` → `uac2_active.audio`). При совпадении частоты и `alt setting` (и выключенном WAV-дампе) выполняется **gapless hot-swap** декодера прямо внутри живого изохронного цикла без `SET_INTERFACE(0)` и без релейного щелчка ЦАП (с ~1 ms затуханием хвоста предыдущего трека в ноль; новый трек идёт 100% bit-perfect с семпла 0). При смене формата/паузе/остановке используются аппаратный mute (`15 ms`), pre-roll тишины (`55 ms` / `110 ms`) и снятие mute после прогрева FIFO (`30 ms` / `75 ms`). Интерфейсы освобождаются при `stop()`, отключении кабеля или потере audio focus (`AUDIOFOCUS_LOSS`). Управление вынесено в `PlaybackSettingsDialog` («Прямой USB-драйвер (UAC2)»). Для верификации bit-perfect в DeltaWave добавлен опциональный неблокирующий USB-дамп (`Записывать USB-дамп (WAV)` → `cache/uac2_stream/uac2_usb_tap.wav` + метаданные `uac2_usb_tap.txt`), пишущий сырой PCM, принятый `USBDEVFS_SUBMITURB`, через отдельный поток `vasyan-uac2-tap` (`sync_channel(64)`).
  - `UsbUac2MediaPlayer` (`SimpleBasePlayer` с `PLAYBACK_TYPE_REMOTE` в `VasyanPlaybackService` + перехват `KEYCODE_VOLUME_UP/DOWN` в `MainActivity`): во время активного UAC2-воспроизведения качельки громкости (в приложении, в фоне и при выключенном экране), системный ползунок One UI и кнопки управления в шторке/на экране блокировки работают напрямую с аппаратной громкостью ЦАП (`30` шагов, `UsbUac2Controller.stepVolume`).
  - `TrackLoudnessStore` сохраняет значения на диске, `AudioLoudnessAnalyzer` измеряет громкость как скачанных файлов, так и удалённых потоков до полного скачивания (`measureRemoteSampledLoudnessDb`) и синхронизирует с воркером (`POST /v1/stream/loudness`).
- **Zero-CPU режим в фоне (`MainActivity.onStop -> setUiForeground(false)`):**
  - В фоне `PlayerController` останавливает `200 ms` тикер позиции (`positionTickerJob`) и не открывает фоновые SSE-потоки лирики (`loadLyrics` вызывается лениво при возврате в UI); `LanConnectManager` не шлёт UDP broadcast'ы и не перебирает `NetworkInterface`; `AppContainer` собирает `userAgent` из `Build.VERSION.RELEASE`/`Build.MODEL` без `WebSettings.getDefaultUserAgent` (не поднимает процесс WebView на 55 МБ).

## Навигация и Моя волна
- **3 независимых keep-alive графа (`VasyanApp.kt` / `KeepAliveTabDeck`):** `TAB_HOME`, `TAB_LIBRARY`, `TAB_SEARCH` имеют собственные `NavHostController` и `NavHost`, остаются смонтированными в памяти (как iOS `TabView`, с мягким прогревом вкладок `650 ms` / `1000 ms` после старта). Для скрытых вкладок `KeepAliveTabDeck` пропускает `measure`/`place` (`0` draw-вызовов и хит-тестов), а единый корневой `BackHandler` направляет «Назад» строго в активную вкладку. Переход к альбому/артисту из `NowPlayingScreen` и `TrackActionSheet` выполняется в активной вкладке.
- **Моя волна (`startMyWave` / `maybeRefillWave`):** автоподгрузка за ≤3 трека до конца очереди (`excludeIds` до 150).

## Порт интерфейса iOS 1.0.0 (поэтапный)
- **Этап 1 (точный 1:1 порт iOS 26 Liquid Glass Home & Floating Dock):**
  - Добавлен акцентный токен `VasyanColors.MintAccent` (`#8CF0EB`, соответствует `mint` в `vasyan-ios`) и ассет логотипа [`vasyan_mark.png`](../vasyan-android/app/src/main/res/drawable/vasyan_mark.png).
  - В [`VasyanComponents.kt`](../vasyan-android/app/src/main/java/app/vasyan/android/ui/components/VasyanComponents.kt) добавлен модификатор `liquidGlassSurface(...)` (единый `hazeEffect`, вертикальный блик и тонкая `0.6.dp` грань преломления), `VasyanWordmark` (силуэт кота без обрезающей рамки + `vasyan`), `ProfileBadge` (круг инициалов `32.dp`) и `VasyanTopActionsCapsule` (стеклянная капсула `44.dp` с LAN-индикатором и профилем).
  - [`HomeScreen.kt`](../vasyan-android/app/src/main/java/app/vasyan/android/ui/home/HomeScreen.kt) полностью повторяет скриншот iOS 26: верхняя плашка удалена — `TransparentHomeHeader` скроллится прямо поверх фонового свечения; 5-карточный веер обложек `WaveCoverFan` над «Моя волна» (без карточки/рамки) с большой белой кнопкой Play `58.dp` и белой активной пилюлей настроения; «Недавно играло >» в виде горизонтальных колонок по 3 строки (следующая колонка подглядывает справа, `52.dp` обложки, сердечко у лайкнутых, кнопка `...`); «Ваши миксы» (`176.dp`, радиус `18.dp`, белая кнопка Play); «Любимые треки >», «Сейчас слушают» (чистые строки прямо на фоне с «Все»/«Свернуть») и «Чаще всего слушаете».
  - [`MiniPlayerBar.kt`](../vasyan-android/app/src/main/java/app/vasyan/android/ui/player/MiniPlayerBar.kt) переведён в плавающую капсулу Liquid Glass (`CircleShape`, `56.dp`, `hazeEffect` + `40.dp` обложка + `playerMarquee` + Play/Pause и `FastForward` + `2.dp` `DockProgress` + отдельная капсула handoff для LAN Remote; свайп влево/вправо и свайп вверх `-42.dp`).
  - [`VasyanApp.kt`](../vasyan-android/app/src/main/java/app/vasyan/android/ui/VasyanApp.kt): полноширинная нижняя панель заменена на плавающую капсулу Liquid Glass (`CircleShape`, `62.dp`, порядок вкладок как на iOS: **Главная · Медиатека · Поиск**, активная вкладка подсвечена внутренней пилюлей).
  - [`TrackRow.kt`](../vasyan-android/app/src/main/java/app/vasyan/android/ui/components/TrackRow.kt): мятный цвет активного `GraphicEq` и перенос строк `maxLines = 2, softWrap = true` на названии трека.
- **Этап 2 (полная физика, анимации, логика и компоненты `NowPlaying`, `Lyrics`, `UpNext`, `SongMenu`):**
  - [`Motion.kt`](../vasyan-android/app/src/main/java/app/vasyan/android/ui/theme/Motion.kt): добавлена функция `VasyanMotion.iosSpring(durationSec, bounce)` (конвертация перцептивных параметров SwiftUI `duration`/`bounce` в Compose `stiffness`/`dampingRatio`); `pressScale` доведён до `MusicPress` (одновременный scale `0.96` + opacity `0.76` на пружине `0.22s / bounce 0.12`).
  - [`PlayerController.kt`](../vasyan-android/app/src/main/java/app/vasyan/android/playback/PlayerController.kt) и [`LyricsController.kt`](../vasyan-android/app/src/main/java/app/vasyan/android/playback/LyricsController.kt): добавлены скорость воспроизведения (`0.5×–2×`, не трогает bit-perfect UAC2), таймер сна (`15/30/45/60 мин`, «Пауза в HH:mm»), `enqueueLast`, `removeFromQueue`, `moveQueueItem`, по-трековый сдвиг лирики `lyricDelay.<trackId>`, принудительный перезапрос `reloadLyrics()` и хранение пользовательских LRC в `filesDir/personal_lyrics/`.
  - [`NowPlayingWidgets.kt`](../vasyan-android/app/src/main/java/app/vasyan/android/ui/player/NowPlayingWidgets.kt): `MinimalScrubber` с iOS-пружиной `6.dp ↔ 11.dp` (`0.25s`), кликабельные `ArtistLinks` для каждого исполнителя дуэта (`LinkAnnotation.Clickable`) и `ActiveOutputVolumeRow` (синхронизирован с LAN Remote / аппаратной громкостью UAC2 / системным `STREAM_MUSIC` через `BroadcastReceiver`).
  - [`NowPlayingLyrics.kt`](../vasyan-android/app/src/main/java/app/vasyan/android/ui/player/NowPlayingLyrics.kt): упреждение `IOS_LYRIC_DISPLAY_LEAD_MS = 220`, масштаб активной/неактивной строки `1.0 ↔ 0.965` от левого края на `iosSpring(0.18s)`, автовозврат через `3.5s` после ручного скролла, диалог синхронизации (`±0,1 с`, «Эта строка звучит сейчас», сброс, «Найти заново») и редактор пользовательского LRC.
  - [`NowPlayingScreen.kt`](../vasyan-android/app/src/main/java/app/vasyan/android/ui/player/NowPlayingScreen.kt): iOS-заголовок с `•••`, обложка `22.dp` с пружиной паузы `0.90 ↔ 1.0` (`0.48s`) и свайпом `54.dp`, стеклянная карточка `LyricPreview` в стабильном слоте `86.dp`, `64.dp` белая кнопка Play, `MintAccent` на Shuffle/Repeat/очереди/выводе, остаток времени со знаком `−`, нижняя стеклянная капсула `PlayerTools` (Вывод / Текст / Загрузка / Скорость и таймер сна / Очередь) и редактируемая шторка `UpNext` (перемещение ↑/↓ и удаление).
  - [`TrackActionSheet.kt`](../vasyan-android/app/src/main/java/app/vasyan/android/ui/components/TrackActionSheet.kt): добавлен пункт «В конец очереди» и отдельные переходы к каждому артисту трека.
- **Интеграция `shayann07/liquidglass` (`dev.shayxo.liquidglass:liquidglass:1.0.0`):**
  - Обновлены AGP `9.3.2`, Kotlin `2.4.21`, `compileSdk = 37` (`minSdk = 26`, `targetSdk = 35`; встроенный Kotlin AGP 9).
  - Настоящее оптическое преломление AGSL (Android 13+, аккуратный fallback на 8–12):
    - В [`VasyanApp.kt`](../vasyan-android/app/src/main/java/app/vasyan/android/ui/VasyanApp.kt) основной shell обёрнут в `LiquidGlassTheme` (отдельно от `NowPlayingScreen`, чтобы нижний бар никогда не перекрывал открытый плеер), нижний бар заменён на настоящий `GlassTabBar` с перетаскиваемой преломляющей линзой (одинаковые геометрия/иконка/вес текста для обоих состояний).
    - [`MiniPlayerBar.kt`](../vasyan-android/app/src/main/java/app/vasyan/android/ui/player/MiniPlayerBar.kt) переведён на `.glassEffect(Glass.TabBar.interactive(), CircleShape)` (и отдельную капсулу handoff на `Glass.Regular`).
    - [`VasyanComponents.kt`](../vasyan-android/app/src/main/java/app/vasyan/android/ui/components/VasyanComponents.kt) (`VasyanTopActionsCapsule`) переведена на `.glassEffect(Glass.Regular.interactive(), CircleShape)`.
    - [`NowPlayingScreen.kt`](../vasyan-android/app/src/main/java/app/vasyan/android/ui/player/NowPlayingScreen.kt) обёрнут в свой `LiquidGlassTheme`: `LyricPreview`, круглая кнопка лайка и нижняя капсула `PlayerTools` используют `.glassEffect(...)` (`Glass.Regular.interactive()` / `Glass.Toolbar`).
  - В [`TrackDownloadManager.kt`](../vasyan-android/app/src/main/java/app/vasyan/android/playback/TrackDownloadManager.kt#L534) убрана лишняя проверка `chunkErr is CancellationException` (строгая проверка Kotlin 2.4.21 `IMPOSSIBLE_IS_CHECK_ERROR`).
  - **Оптимизация LiquidGlass и синхронизация `GlassTabBar`:** в `VasyanApp.kt` вместо Material3 `Scaffold` (`SubcomposeLayout`, который откладывает композицию `bottomBar` на фазу layout после `GlassOverlay`/`PortalContent`) используется обычный `Box` прямо внутри `LiquidGlassTheme` с `KeepAliveTabDeck` (3 keep-alive `NavHost` с мгновенным переключением без пересборки UI-дерева), а `GlassTabBarStyle.Calm(dark = true)` закэширован через `remember`, чтобы `GlassTabBar` оставался в корневой композиции и линза не отскакивала обратно на «Главная». Изолированы `200 ms` тики `positionMs` (подписка на полный `PlaybackUiState` вынесена в `NowPlayingScreen`, в `MiniPlayerBar` прогресс изолирован в `MiniPlayerDockProgress`), убраны дублирующие `Haze`-слои на `HomeScreen`, `LibraryScreen` и `SearchScreen`, для скроллящейся `VasyanTopActionsCapsule` оставлено лёгкое полупрозрачное стекло (без лишнего 3-го шейдера), включён `renderScale = 0.65f` в обоих `LiquidGlassTheme`.
