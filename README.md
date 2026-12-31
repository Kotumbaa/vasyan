<p align="center">
  <img src="docs/vasyan.svg" width="100%" alt="Васян">
</p>
<p align="center">
  <strong>Музыкальный плеер для iPhone, Mac, Android и Windows</strong><br>
  Собирайте плейлисты, читайте текст в такт музыке и передавайте очередь с компьютера на телефон.
</p>
<p align="center">
  <a href="#скачать">Скачать</a>　·　<a href="#lan-connect">LAN Connect</a>　·　<a href="#разработка">Разработка</a>　·　<a href="https://github.com/Kotumbaa/vasyan/releases">Все версии</a>
</p>

## Скачать

| Платформа | Версия | Установка |
| --- | --- | --- |
| **iPhone** · iOS 17+ | [1.0.0](https://github.com/Kotumbaa/vasyan/releases/tag/ios-v1.0.0) | [Скачать IPA](https://github.com/Kotumbaa/vasyan/releases/download/ios-v1.0.0/Vasyan-1.0.0-unsigned.ipa) · [Как подписать](vasyan-ios/README.md#установка-из-ipa) |
| **Mac** · Apple Silicon, macOS 13+ | [0.3.5](https://github.com/Kotumbaa/vasyan/releases/tag/macos-v0.3.5) | [Скачать ZIP](https://github.com/Kotumbaa/vasyan/releases/download/macos-v0.3.5/Vasyan-0.3.5-macos-arm64.zip) |
| **Windows** · 10/11 x64 | [0.3.2](https://github.com/Kotumbaa/vasyan/releases/tag/win-v0.3.2) | [Скачать EXE](https://github.com/Kotumbaa/vasyan/releases/download/win-v0.3.2/vasyan-gpui.exe) · [ZIP](https://github.com/Kotumbaa/vasyan/releases/download/win-v0.3.2/Vasyan-0.3.2-win-x64.zip) |
| **Android** · 8.0+, arm64 | [0.5.0](https://github.com/Kotumbaa/vasyan/releases/tag/v0.5.0) | [Скачать APK](https://github.com/Kotumbaa/vasyan/releases/download/v0.5.0/app-debug.apk) |

**На iPhone** подпишите IPA своим Apple Account на компьютере или откройте проект в Xcode. Для обновления используйте прежние Team и Bundle Identifier. [Инструкция для Xcode](vasyan-ios/README.md#установка-через-xcode)

**На Mac** распакуйте ZIP и перенесите приложение в «Программы». Если Васян уже установлен, проверьте обновления в настройках. Сборка подписана локально, без нотариализации Apple.

### Mac · 0.3.5

- **[Моя волна](docs/MACOS.md#моя-волна)** показывает очередь прямо на главной. Нажмите на обложку слева, чтобы вернуться к прошлой песне, или справа, чтобы включить следующую. Центральная обложка управляет паузой.
- **[Таймер сна](docs/MACOS.md#таймер-сна)** поставит музыку на паузу через 15, 30, 45 или 60 минут. Очередь сохранится.

## В плеере

<p align="center">
  <a href="docs/assets/home.png"><img src="docs/assets/home.png" width="49%" alt="Главная страница Васяна на Windows"></a>
  <a href="docs/assets/now-playing.png"><img src="docs/assets/now-playing.png" width="49%" alt="Текст песни в полноэкранном плеере на Windows"></a><br>
  <sub>Windows · Главная и синхронный текст</sub>
</p>

- **Моя волна** подбирает следующие песни с учётом лайков, повторов и пропусков. На главной также доступны персональные миксы и чарт «Сейчас слушают».
- **Поиск** на iPhone и Mac обновляется по мере ввода, учитывает транслитерацию и объединяет совпадающие записи. В карточке трека можно выбрать исполнителя дуэта.
- **Медиатека** хранит избранное, историю и плейлисты в аккаунте. На iPhone можно добавить свои записи из «Файлов».
- **Звук** на iPhone и Mac автоматически выравнивается по воспринимаемой громкости. Плавность перехода между песнями можно настроить в плеере.

## LAN Connect

1. Подключите телефон и компьютер к одной локальной сети и войдите в один аккаунт Васяна.
2. Разрешите доступ к локальной сети и запустите трек на компьютере.
3. Выберите компьютер в плеере телефона. Можно управлять паузой, громкостью и переключением песен или продолжить прослушивание на телефоне.

При передаче с Mac на iPhone исходный плеер ждёт подтверждения запуска. Вместе с текущей позицией передаётся очередь до 500 записей. Локальные файлы остаются на своём устройстве. [Обнаружение устройств и диагностика](docs/LAN_CONNECT.md)

## Разработка

| Компонент | Стек | С чего начать |
| --- | --- | --- |
| [iPhone](vasyan-ios/) | SwiftUI, AVFoundation, URLSession | [Xcode и сборка IPA](vasyan-ios/README.md) |
| [Mac и Windows](vasyan-desktop/) | Rust, GPUI, Symphonia | [macOS](docs/MACOS.md) · [Настольный клиент](docs/DESKTOP.md) |
| [Android](vasyan-android/) | Kotlin, Compose, Media3, UniFFI | [Android](docs/ANDROID.md) |
| [Сервер](vasyan-worker/) | TypeScript, Cloudflare Workers, D1 | [API и публикация](docs/WORKER.md) |

Настольный клиент и Android используют общее ядро Rust. У iPhone собственный аудиоплеер на Swift. Клиенты синхронизируют медиатеку через HTTPS, а команды LAN Connect передают напрямую по локальной сети.

<details>
<summary><strong>Собрать приложения Apple из исходников</strong></summary>

Запускайте команды из корня репозитория на Mac. Для iPhone нужен Xcode 26.1+, для настольного клиента также понадобится стабильный Rust.

```sh
# iPhone
bash vasyan-ios/ci.sh

# Mac
(cd vasyan-desktop && bash scripts/package-macos.sh)
```

IPA и контрольная сумма появятся в `vasyan-ios/build/unsigned/`, архив Mac и его контрольная сумма — в `vasyan-desktop/dist/`.

</details>

[Руководство разработчика](docs/DEVELOPMENT.md) · [Архитектура](docs/ARCHITECTURE.md) · [Сообщить об ошибке](https://github.com/Kotumbaa/vasyan/issues)
