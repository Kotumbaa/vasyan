<p align="center">
  <img src="docs/vasyan.svg" alt="vasyan" width="100%">
</p>

<p align="center">
  <strong>Музыкальный плеер для компьютера и Android</strong><br>
  Слушай музыку на компьютере, управляй ею с телефона и продолжай слушать на Android.
</p>

<p align="center">
  <a href="#скачать"><strong>Скачать</strong></a> &nbsp;·&nbsp;
  <a href="#два-устройства-один-плеер">LAN Connect</a> &nbsp;·&nbsp;
  <a href="docs/DEVELOPMENT.md">Собрать из исходников</a> &nbsp;·&nbsp;
  <a href="docs/ARCHITECTURE.md">Архитектура</a>
</p>

## Скачать

| Устройство | Сборка | Скачать |
| --- | --- | --- |
| **Windows** · 10/11 x64 (Rust + GPUI) | [0.2.0](https://github.com/Kotumbaa/vasyan/releases/tag/win-v0.2.0) | [**EXE**](https://github.com/Kotumbaa/vasyan/releases/download/win-v0.2.0/vasyan-gpui.exe) · [ZIP](https://github.com/Kotumbaa/vasyan/releases/download/win-v0.2.0/Vasyan-0.2.0-win-x64.zip) |
| **Windows** · 10/11 x64, тестовая с регистрацией | [0.2.1](https://github.com/Kotumbaa/vasyan/releases/tag/win-v0.2.1) | [**EXE**](https://github.com/Kotumbaa/vasyan/releases/download/win-v0.2.1/vasyan-gpui.exe) · [ZIP](https://github.com/Kotumbaa/vasyan/releases/download/win-v0.2.1/Vasyan-0.2.1-win-x64.zip) |
| **Android** · 8.0+ (`arm64-v8a`, Rust core) | [0.4.0](https://github.com/Kotumbaa/vasyan/releases/tag/v0.4.0) | [**APK**](https://github.com/Kotumbaa/vasyan/releases/download/v0.4.0/app-debug.apk) |
| **Mac с Apple Silicon** · macOS 13+ (архив) | [0.2.12 beta 1](https://github.com/Kotumbaa/vasyan/releases/tag/macos-v0.2.12-beta.1) | [**DMG**](https://github.com/Kotumbaa/vasyan/releases/download/macos-v0.2.12-beta.1/Vasyan-0.2.12-arm64.dmg) · [ZIP](https://github.com/Kotumbaa/vasyan/releases/download/macos-v0.2.12-beta.1/Vasyan-0.2.12-arm64.zip) |

**На Windows** в тестовой версии 0.2.1 нажмите «Регистрация», введите почту, имя пользователя и пароль Vasyan, затем выберите «Создать аккаунт». Если аккаунт уже есть на телефоне, используйте его данные для входа. В 0.2.0 доступен только вход.

**На Android** открой скачанный APK на телефоне. Встроенная проверка обновлений сама уведомит о новых релизах на GitHub (также доступна в «Медиатека → Настройки»).

**На Mac** открой DMG и перетащи Vasyan в «Программы». Бета подписана локально и не прошла нотаризацию Apple. [Проверки и ограничения беты](https://github.com/Kotumbaa/vasyan/releases/tag/macos-v0.2.12-beta.1).

Версии для iPhone пока нет, но Swift-биндинги общего Rust-ядра уже генерируются в `vasyan-desktop/bindings/swift/`.

## Возможности

- **Единое Rust-ядро (`vasyan-core` + `vasyan-ffi`):** один общий движок для ПК, Android (через UniFFI) и будущего iOS — API, резолв потоков (`YouTube Music` + `SoundCloud` fallback), YouTube TV OAuth (`google.com/device`), скачивание треков, замер громкости (ITU-R BS.1770) и логика очереди.
- **«Моя волна»:** персональный поток с балансом exploitation/exploration на базе **UCT/UCB1 + Thompson Sampling** по лайкам, дослушиваниям, повторам и скипам. Режимы: «Для меня», «Любимое», «Незнакомое», «Бодрое», «Спокойное».
- **Медиатека и офлайн:** избранное, плейлисты, импорт плейлистов из Spotify, офлайн-загрузки с нормализацией громкости и синхронизированные тексты песен (LRC).

<p align="center">
  <a href="docs/assets/home.png"><img src="docs/assets/home.png" width="48%" alt="Главная: Моя волна и персональные миксы"></a>
  <a href="docs/assets/now-playing.png"><img src="docs/assets/now-playing.png" width="48%" alt="Полноэкранный плеер с текстом песни"></a>
  <br><sub>Главная страница и полноэкранный плеер нативного клиента Vasyan для Windows (Rust + GPUI).</sub>
</p>

## Два устройства, один плеер

1. Подключи компьютер и Android к одной доверенной сети и войди в один аккаунт Vasyan на обоих устройствах.
2. Запусти трек на компьютере. Когда телефон обнаружит его через **LAN Connect**, в плеере появится панель удалённого управления.
3. С телефона можно поставить трек на паузу, переключить его, изменить громкость или перехватить воспроизведение на телефон.

Управление работает по локальной сети (UDP `45788` / WebSocket `45789`). Избранное, плейлисты и история синхронизируются через сервер проекта. [Что проверить, если устройства не видят друг друга](docs/DEVELOPMENT.md#lan-connect).

## Код и документация

| Компонент | Назначение |
| --- | --- |
| [`vasyan-desktop`](vasyan-desktop/) | Нативный клиент на Rust + GPUI (`vasyan-gpui`), общее ядро `vasyan-core` и UniFFI-слой `vasyan-ffi` (Kotlin + Swift) |
| [`vasyan-android`](vasyan-android/) | Android-приложение (`app.vasyan.android`) на Kotlin, Jetpack Compose, Media3 и нативном `vasyan-ffi` |
| [`vasyan-worker`](vasyan-worker/) | Self-hosted бэкенд на Cloudflare Workers, D1 и Workers AI |

[Настройка и сборка](docs/DEVELOPMENT.md) · [Схема и API](docs/ARCHITECTURE.md) · [Все релизы](https://github.com/Kotumbaa/vasyan/releases)
