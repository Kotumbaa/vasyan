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
| **Windows** · 10/11 x64 (GPUI) | [0.1.0](https://github.com/Kotumbaa/vasyan/releases/tag/win-v0.1.0) | [**EXE**](https://github.com/Kotumbaa/vasyan/releases/download/win-v0.1.0/vasyan-gpui.exe) · [ZIP](https://github.com/Kotumbaa/vasyan/releases/download/win-v0.1.0/Vasyan-0.1.0-win-x64.zip) |
| **Mac с Apple Silicon** · macOS 13+ | [0.2.12 beta 1](https://github.com/Kotumbaa/vasyan/releases/tag/macos-v0.2.12-beta.1) | [**DMG**](https://github.com/Kotumbaa/vasyan/releases/download/macos-v0.2.12-beta.1/Vasyan-0.2.12-arm64.dmg) · [ZIP](https://github.com/Kotumbaa/vasyan/releases/download/macos-v0.2.12-beta.1/Vasyan-0.2.12-arm64.zip) |
| **Android** · 8.0+ | [0.3.0](https://github.com/Kotumbaa/vasyan/releases/tag/v0.3.0) | [**APK**](https://github.com/Kotumbaa/vasyan/releases/download/v0.3.0/app-debug.apk) · отладочная сборка |

**На Mac** открой DMG и перетащи Vasyan в «Программы». Бета подписана локально и не прошла нотаризацию Apple. macOS может заблокировать запуск. [Проверки и ограничения беты](https://github.com/Kotumbaa/vasyan/releases/tag/macos-v0.2.12-beta.1).

**На Android** открой скачанный APK на телефоне.

Для Windows, Linux и Mac с Intel есть [конфигурации сборки](docs/DEVELOPMENT.md#другие-платформы). Версии для iPhone пока нет.

## Возможности

- **«Моя волна»** подбирает треки по истории и лайкам. Выбери «Незнакомое», «Бодрое» или «Спокойное», чтобы изменить подборку.
- **Медиатека** хранит избранное и плейлисты в аккаунте. Можно импортировать плейлист из Spotify или добавить свои аудиофайлы на компьютере.
- **Тексты песен** прокручиваются в такт музыке, если для трека есть синхронизированный текст.

<p align="center">
  <a href="liner-desktop/.github/assets/library.png"><img src="liner-desktop/.github/assets/library.png" width="48%" alt="Медиатека с плейлистами и любимыми треками"></a>
  <a href="liner-desktop/.github/assets/lyrics.png"><img src="liner-desktop/.github/assets/lyrics.png" width="48%" alt="Полноэкранный плеер с текстом песни"></a>
  <br><sub>Медиатека и полноэкранный плеер. Скриншоты настольного клиента Liner, на котором основан Vasyan.</sub>
</p>

## Два устройства, один плеер

1. Подключи компьютер и Android к одной доверенной сети и войди в один аккаунт Vasyan на обоих устройствах.
2. Запусти трек на компьютере. Когда телефон обнаружит его через **LAN Connect**, в плеере появится панель удалённого управления.
3. С телефона можно поставить трек на паузу, переключить его или продолжить слушать на самом телефоне.

Управление работает по локальной сети. Избранное, плейлисты и история синхронизируются через сервер проекта. [Что проверить, если устройства не видят друг друга](docs/DEVELOPMENT.md#lan-connect).

## Код и документация

| Компонент | Назначение |
| --- | --- |
| [`liner-desktop`](liner-desktop/README.md) | Настольный плеер на Electron, React и Vite |
| [`liner-android`](liner-android/) | Приложение на Kotlin, Jetpack Compose и Media3 |
| [`liner-worker`](liner-worker/) | API на Cloudflare Workers, база D1 и рекомендации |

[Настройка и сборка](docs/DEVELOPMENT.md) · [Схема и API](docs/ARCHITECTURE.md) · [Все релизы](https://github.com/Kotumbaa/vasyan/releases)

Vasyan — форк Liner. Условия использования, изменения и распространения настольного клиента приведены в [лицензии Liner](liner-desktop/LICENSE).
