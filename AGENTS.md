# AGENTS.md — `c:\liner_mod` (`vasyan`)

Экосистема **vasyan** (форк Liner): self-hosted Cloudflare Worker бэкенд, нативный Rust десктоп-клиент (`vasyan-gpui` / `vasyan-core`, а архивная Electron-версия `liner-desktop/` вынесена в ветку `archive/electron`) и Android-клиент (Kotlin + Jetpack Compose + Media3 + `vasyan-ffi`). Этот файл — компактная карта и единый свод инвариантов. Детали по каждой подсистеме вынесены в тематические документы в `docs\`:

- **Бэкенд (`liner-worker/`):** `docs\WORKER.md`
- **Десктоп (`liner-desktop/` + `liner-desktop-rs/`):** `docs\DESKTOP.md`
- **Android (`liner-android/`):** `docs\ANDROID.md`
- **Дизайн-система «Atmospheric Monochrome Glass»:** `docs\DESIGN_SYSTEM.md` (и `liner-desktop\docs\DESIGN.md`)
- **Протокол LAN Connect:** `docs\LAN_CONNECT.md`
- **Операционные runbook'и (D1, ADB, `logcat`, деплой, сборка):** `.agents\skills\vasyan-ops\SKILL.md`

---

## 1. Карта репозитория

[README](README.md) содержит таблицу опубликованных сборок. [Руководство разработчика](docs/DEVELOPMENT.md) описывает установку зависимостей, сборку и проверки. [Схема компонентов](docs/ARCHITECTURE.md) разделяет запросы к Worker и управление по LAN.

```text
c:\liner_mod\
├── AGENTS.md                         # Главная карта и критические инварианты (< 24 KB)
├── docs\                             # Тематические доки: WORKER.md, DESKTOP.md, ANDROID.md, DESIGN_SYSTEM.md, LAN_CONNECT.md, ARCHITECTURE.md
├── .agents\skills\vasyan-ops\        # Операционные runbook'и (SKILL.md)
├── playlist-to-likes.js              # Утилита переноса треков плейлиста в лайки
├── liner-worker\                     # REST + SSE бэкенд (Cloudflare Workers + D1 + Workers AI)
├── liner-desktop-rs\                 # Нативный Rust десктоп-клиент (vasyan-gpui + vasyan-core + vasyan-ffi)
└── liner-android\                    # Kotlin + Jetpack Compose + Media3 + Rust vasyan-ffi Android-клиент
```

---

## 2. Environment & Tooling Gotchas (Windows / PowerShell)
- **Shell (PowerShell 5.1):** Используй `;` (не `&&`). Gradle `-P` флаги с точками бери в кавычки: `.\gradlew.bat assembleDebug "-Pliner.apiBaseUrl=..."`.
- **pnpm:** Всегда вызывай `npx --yes pnpm <cmd>` в `liner-desktop`.
- **Android SDK / ADB:** `C:\Users\svyat\AppData\Local\Android\Sdk\platform-tools\adb.exe`.
  - Телефон (`192.168.1.231`) при включённой «Отладке по Wi-Fi» сам появляется по mDNS (`adb-..._adb-tls-connect._tcp`): запускай `adb start-server; Start-Sleep -Seconds 2; adb devices` и бери устройство из списка, не спрашивая порт. Ручной `adb connect 192.168.1.231:<port>` нужен только если `adb devices` пуст.
- **Gradle base URL precedence:** `gradle.properties` читается раньше `local.properties`.
- **Упаковка Desktop:** Закрывай `liner.exe` (включая трей) перед `electron-builder --win`, иначе `EBUSY`.
- **PowerShell-скрипты и API:** Не пиши сложные `node -e` / `curl.exe -d '{...}'` (ломаются кавычки); используй scratch-файл в `<Artifact Directory>\scratch\*.js` или `Invoke-RestMethod`.

---

## 3. Критические инварианты бэкенда, Auth и ребрендинга
- **Worker URL:** `https://liner-worker.vasyan.workers.dev` (лимит `100k req/day`), D1: `liner-db` (`da54d369-1579-47ef-9fce-d0110fbde605`).
- **`/v1/auth/refresh`:** Никогда не делать деструктивный отзыв `refresh_tokens` при обновлении access-токена (параллельные запросы разлогинят клиента). `AuthSession.expiresAt` всегда в миллисекундах.
- **Rebranding:** Весь видимый UI, заголовки, установщики и Android `app_name` — **`vasyan`**. **Не переименовывать** внутренние ключи: `fun.tryliner.android`, `com.hkamori.liner`, `executableName: "liner"`, `linerElectron`, `liner-connect-beacon`, `LINER_DISCOVER`, `liner://`.

---

## 4. Стриминг, анти-DPI и фоновая работа
- **Запрет userspace DPI-прокси на Android:** Не добавлять `zapret`/userspace DPI-desync прокси в `liner-android` (на ISP работает только kernel-level `hostfakesplit`/`ts`).
- **SoundCloud Stream Relay (`streamProxy.ts`):** Используется для `sp:*`, `sc:*` и как fallback при недоступности YouTube; поиск SoundCloud ранжирует до 15 кандидатов с учётом `durationMs` и штрафом за `slowed/reverb/remix/cover/live`.
- **Android стриминг и Zero-CPU в фоне:** Подробности в `docs\ANDROID.md` (гонка `600 ms` / приоритет платформы `PlaybackPreferencesStore`, адаптивные чанки `64 KB → 2 MB`, статическая нормализация громкости через `player.volume` + `TrackLoudnessStore` + `AudioLoudnessAnalyzer`, авто-ретрай при смене сети, остановка тикера `200 ms`, SSE-лирики и UDP-поиска при `MainActivity.onStop`).
- **LAN Connect:** Строго по локальной сети (UDP `45788`, WS `45789`, Inverted Master–Slave, `2500 ms` claim grace) — см. `docs\LAN_CONNECT.md`.

---

## 5. Дизайн-система и UI-инварианты
- **«Atmospheric Monochrome Glass»:** База `0xFF0D0F14` (**никогда не `#000000`**), цвет задаёт обложка (`AtmosphericBackdrop` + `CoverAmbientExtractor`), **никаких видимых `1.dp`/`1px` рамок**, шрифт `Geist` + `IBM Plex Sans` (`vasyan-gpui`) / `SfProFamily` (Android), кривые и пружины из `LinerMotion` с поддержкой `rememberReducedMotion()`. Все токены и правила анимаций — в `docs\DESIGN_SYSTEM.md`.
- **Обязательное правило анимаций (все платформы):** Любое новое появление, закрытие, переключение, нажатие или раскрытие элементов UI (вкладки, контекстные меню, модалки, кнопки, ховеры, скролл) **всегда** анимируется на пружинах/кривых дизайн-системы (`Spring1D` / `HoverMap` на `180Hz+` в `vasyan-gpui`, `LinerMotion` в `liner-android`) с уважением `reduced_motion` — никаких мгновенных скачков без перехода.
- **Обязательные UI-правила Android:**
  - **100% русский интерфейс** (включая `LoginScreen`); заголовок Home — `vasyan`.
  - **Один общий `LocalAppHazeState`** в `LinerApp` для верхней и нижней плашек; **никогда не вкладывать `hazeSource` в `hazeSource`**.
  - **Перенос строк (`softWrap = true`)** вместо обрезки троеточием на названиях треков, артистах и тексте; стабильный слот `86.dp` под Spotify-превью лирики в `NowPlayingScreen`.
  - **Навигация (`LinerApp.kt`):** 3 независимых вложенных графа (`TAB_HOME`, `TAB_SEARCH`, `TAB_LIBRARY`), подсветка через `destination.hierarchy`, переход к альбому по тапу на название трека в плеере.

---

## 6. Команды проверки и сборки
- **Worker (`liner-worker`):** `npx tsc --noEmit` | `npx wrangler deploy`
- **Desktop Electron (`liner-desktop`):** `npx --yes pnpm exec tsc -b; npx --yes pnpm exec vite build` | `npx --yes pnpm electron:build:win`
- **Desktop Rust (`liner-desktop-rs`):** `cargo test --workspace` | `cargo build --release -p vasyan-gpui` (или `cargo build --release`)
- **Android (`liner-android`):** `.\gradlew.bat testDebugUnitTest assembleDebug`
- **macOS / Apple Silicon (Electron):** [локальная сборка](docs/DEVELOPMENT.md#mac-с-apple-silicon) (`macos-v0.2.12-beta.1` на `feb3080`, `v0.3.0` — Android; при выпуске обновляй таблицу в `README.md`).

---

## 7. Documentation & Git Push Rules
- **Обновление доков:** После каждого существенного фикса, апдейта или архитектурного изменения обновляй соответствующий тематический документ в `docs\` (и при необходимости `AGENTS.md`), чтобы следующие агенты видели актуальную картину. **Размер `AGENTS.md` строго держать < `24 000` байт** (лимит always-on правила, иначе система обрезает хвост файла).
- **Push на GitHub:** После завершения правок, обновления доков и успешной проверки сборок/тестов коммить и пушить изменения в единый монорепозиторий **`origin`** (`Kotumbaa/vasyan`, текущая рабочая ветка — например `main` или `desktop-rust`; в `upstream` не пушить). Перед пушем проверять `git status` и не коммитить секреты и бинарные артефакты (`node_modules`, `build`, `dist`, `release`, `target`, `.wrangler`, `*.apk`).
