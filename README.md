<p align="center">
  <img src="docs/vasyan.svg" width="100%" alt="Васян">
</p>

<p align="center">
  <strong>Музыкальный плеер для iPhone, Android, Mac и Windows</strong><br>
  Включите альбом на компьютере и продолжите на телефоне с того же места.
</p>

<p align="center">
  <a href="#скачать"><strong>Скачать</strong></a>　·　<a href="#возможности">Возможности</a>　·　<a href="#lan-connect">LAN Connect</a>　·　<a href="#разработка">Разработка</a>
</p>

## Скачать

<p align="center">
  <a href="https://github.com/Kotumbaa/vasyan/releases/download/ios-v1.0.0/Vasyan-1.0.0-unsigned.ipa"><img src="docs/assets/download/iphone.svg" width="152" alt="Скачать IPA для iPhone"></a>
  <a href="https://github.com/Kotumbaa/vasyan/releases/download/v0.5.0/app-debug.apk"><img src="docs/assets/download/android.svg" width="152" alt="Скачать APK для Android"></a>
  <a href="https://github.com/Kotumbaa/vasyan/releases/download/macos-v0.3.5/Vasyan-0.3.5-macos-arm64.zip"><img src="docs/assets/download/mac.svg" width="152" alt="Скачать ZIP для Mac"></a>
  <a href="https://github.com/Kotumbaa/vasyan/releases/download/win-v0.3.2/vasyan-gpui.exe"><img src="docs/assets/download/windows.svg" width="152" alt="Скачать EXE для Windows"></a>
</p>

<p align="center">
  Для iPhone нужно <a href="vasyan-ios/README.md#установка-из-ipa">подписать IPA на компьютере</a>. Для Mac нужен Apple Silicon.
</p>

<details>
<summary><strong>Установка, системные требования и версии</strong></summary>

| Платформа | Система | Как установить |
| --- | --- | --- |
| [iPhone 1.0.0](https://github.com/Kotumbaa/vasyan/releases/tag/ios-v1.0.0) | iOS 17+ | [Подпишите IPA](vasyan-ios/README.md#установка-из-ipa) своим Apple Account или [соберите в Xcode](vasyan-ios/README.md#установка-через-xcode). При обновлении сохраните прежние Team и Bundle Identifier. |
| [Android 0.5.0](https://github.com/Kotumbaa/vasyan/releases/tag/v0.5.0) | Android 8.0+, arm64 | Откройте скачанный APK на телефоне и подтвердите установку. |
| [Mac 0.3.5](https://github.com/Kotumbaa/vasyan/releases/tag/macos-v0.3.5) | macOS 13+, Apple Silicon | Распакуйте ZIP и перенесите приложение в «Программы». Сборка подписана локально, без нотариализации Apple. Обновления доступны в настройках. |
| [Windows 0.3.2](https://github.com/Kotumbaa/vasyan/releases/tag/win-v0.3.2) | Windows 10 или 11, x64 | Запустите EXE или распакуйте [ZIP](https://github.com/Kotumbaa/vasyan/releases/download/win-v0.3.2/Vasyan-0.3.2-win-x64.zip) и запустите плеер из папки. |

[Все сборки и история изменений](https://github.com/Kotumbaa/vasyan/releases)

</details>

## Возможности

<p align="center">
  <a href="docs/assets/home.png"><img src="docs/assets/home.png" width="49%" alt="Главная с настроениями «Моей волны» и персональными миксами"></a>
  <a href="docs/assets/now-playing.png"><img src="docs/assets/now-playing.png" width="49%" alt="Плеер с обложкой альбома и синхронным текстом песни"></a><br>
  <sub>Васян на Windows · Главная и экран «Сейчас играет»</sub>
</p>

**«Моя волна»** подбирает музыку по лайкам, повторам и пропускам. Выберите «Любимое», чтобы вернуться к знакомым песням, или «Незнакомое», чтобы открыть новых исполнителей.

**Единый поиск** объединяет результаты из каталогов YouTube Music, SoundCloud и Spotify. Попробуйте ввести `kino` на iPhone, чтобы найти группу «Кино». Возможность прослушать запись зависит от источника.

**Медиатека** синхронизирует избранное, плейлисты и историю через аккаунт Васяна. На iPhone можно добавить свои записи из «Файлов».

**Синхронный текст** движется в такт музыке. Плеер подсвечивает текущую строку и подбирает цвет фона по обложке альбома.

**Выравнивание громкости** на Mac и iPhone сглаживает перепады между песнями. В настройках можно выбрать длительность плавного перехода.

## LAN Connect

Управляйте музыкой на компьютере с телефона. Когда пора выходить, перенесите очередь на телефон.

1. Подключите оба устройства к одной локальной сети и войдите в один аккаунт Васяна.
2. Разрешите доступ к локальной сети и включите музыку на компьютере.
3. Выберите компьютер в плеере телефона. Теперь можно менять громкость, переключать треки и ставить музыку на паузу.

Между Mac и iPhone передаются позиция в песне и до 500 треков очереди. Локальные файлы остаются на устройстве, куда вы их добавили.

[Как устройства находят друг друга и что проверить при сбое](docs/LAN_CONNECT.md)

## Разработка

Настольные приложения и Android используют общее [ядро на Rust](vasyan-desktop/crates/vasyan-core/). На iPhone за воспроизведение отвечает AVFoundation. Медиатека синхронизируется через сервер, а команды LAN Connect идут напрямую между устройствами.

| Компонент | Технологии | Документация |
| --- | --- | --- |
| [iPhone](vasyan-ios/) | SwiftUI, AVFoundation | [Xcode и сборка IPA](vasyan-ios/README.md) |
| [Android](vasyan-android/) | Kotlin, Jetpack Compose, Media3, UniFFI | [Клиент](docs/ANDROID.md) · [Сборка](docs/DEVELOPMENT.md#android) |
| [Mac и Windows](vasyan-desktop/) | Rust, GPUI, Symphonia | [macOS](docs/MACOS.md) · [Настольный клиент](docs/DESKTOP.md) |
| [Сервер](vasyan-worker/) | TypeScript, Cloudflare Workers, D1 | [API](docs/WORKER.md) · [Локальный запуск](docs/DEVELOPMENT.md#worker-и-локальная-база) |

<details>
<summary><strong>Собрать приложения Apple из исходников</strong></summary>

Выполните команды на Mac из корня репозитория. Для iPhone нужен Xcode 26.1 или новее. Для сборки под macOS установите [Rust и инструменты Apple](docs/DEVELOPMENT.md#mac-с-apple-silicon).

```sh
# iPhone
bash vasyan-ios/ci.sh

# Mac
(cd vasyan-desktop && bash scripts/package-macos.sh)
```

IPA и контрольная сумма появятся в `vasyan-ios/build/unsigned/`, архив Mac и его контрольная сумма — в `vasyan-desktop/dist/`.

</details>

---

<p align="center">
  <a href="docs/DEVELOPMENT.md">Руководство разработчика</a>　·　<a href="docs/ARCHITECTURE.md">Архитектура</a>　·　<a href="https://github.com/Kotumbaa/vasyan/issues">Сообщить об ошибке</a>　·　<a href="https://github.com/Kotumbaa/vasyan/releases">Все версии</a>
</p>
