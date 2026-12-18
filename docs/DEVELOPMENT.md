# Сборка и разработка

[Главная и готовые сборки](../README.md) · [Архитектура](ARCHITECTURE.md)

Для работы над одним клиентом достаточно установить его зависимости. По умолчанию оба клиента подключаются к серверу Vasyan. Для разработки с тестовыми данными можно запустить Worker отдельно. Перед запуском и публикацией учитывайте [условия лицензии настольного клиента](../liner-desktop/LICENSE).

```sh
git clone https://github.com/Kotumbaa/vasyan.git
cd vasyan
```

Каждый раздел начинается в корне репозитория, если не указано иное.

## Настольный клиент

Для текущего набора зависимостей подойдут Node.js 22.22.2+ в ветке 22 или 24.15.0+ в ветке 24 и pnpm 10. Первый запуск требует интернета для загрузки пакетов и Electron.

```sh
cd liner-desktop
pnpm install --frozen-lockfile --ignore-scripts
node node_modules/electron/install.js
pnpm dev
```

Vite запустит Electron и будет обновлять интерфейс при изменениях. Остановите процесс через Ctrl+C. Остальные команды запускаются из той же папки.

| Команда | Что проверяет или создаёт |
| --- | --- |
| `pnpm build` | Проверяет типы, собирает интерфейс в `dist/` и процессы Electron в `dist-electron/` |
| `pnpm test` | Запускает Vitest |
| `pnpm check` | Запускает линтер, проверку форматирования, сборку и тесты по очереди |

### Mac с Apple Silicon

Для локального тестирования достаточно Command Line Tools и Node.js под arm64. Команда `node -p process.arch` должна вывести `arm64`. Полный Xcode и платная учётная запись Apple не требуются.

После установки зависимостей выполните блок целиком в терминале из `liner-desktop/`. Он создаёт иконку из `public/icon.png`, временно собирает приложение вне папок синхронизации и проверяет локальную подпись. В исходниках нет файла `build/icon-mac.png`, который указан в стандартной конфигурации.

```sh
(
  set -eu
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT

  sips -s format icns public/icon.png --out "$work/icon.icns"
  pnpm build
  CSC_IDENTITY_AUTO_DISCOVERY=false pnpm exec electron-builder \
    --mac dir --arm64 --publish never \
    -c.electronDist=node_modules/electron/dist \
    -c.directories.output="$work/out" -c.mac.icon="$work/icon.icns" \
    -c.mac.identity=- -c.mac.hardenedRuntime=false -c.mac.notarize=false

  mv "$work/out/mac-arm64/liner.app" "$work/Vasyan.app"
  codesign --verify --deep --strict "$work/Vasyan.app"
  mkdir -p release
  ditto -c -k --keepParent "$work/Vasyan.app" release/Vasyan-local-arm64.zip
)
```

Результат — `liner-desktop/release/Vasyan-local-arm64.zip`. Повторная сборка заменит этот архив. Распакуйте его и перенесите `Vasyan.app` в «Программы». Внутреннее имя исполняемого файла — `liner`.

Эта конфигурация предназначена для локальной проверки. Она использует подпись ad hoc без Hardened Runtime, Developer ID и нотаризации. Для распространения нужны отдельная проверка прав и настройка подписи.

### Проверка беты macOS

В [бете 0.2.12](https://github.com/Kotumbaa/vasyan/releases/tag/macos-v0.2.12-beta.1) на коммите `feb3080` прошли 1023 из 1043 тестов. В 10 тестах аудиоэффектов у тестовой реализации AudioContext отсутствует `createDynamicsCompressor`. Этот результат получен с Node.js 25.8.1 и `NODE_OPTIONS=--no-experimental-webstorage`, чтобы Vitest использовал хранилище jsdom.

При подготовке беты проверены подпись и целостность архивов. Запуск, вход и воспроизведение остаются непроверенными. Для ручной проверки найдите трек, включите его, поставьте на паузу и перемотайте. Затем добавьте его в избранное и проверьте синхронизацию с Android.

Чтобы проверить скачанный DMG, выполните `shasum -a 256 Vasyan-0.2.12-arm64.dmg` в папке с файлом и сравните результат с SHA-256 на странице релиза. Такой же способ подходит для ZIP. Совпадение подтверждает целостность загрузки.

### Другие платформы

В [package.json](../liner-desktop/package.json) есть конфигурации упаковки для Windows, Linux и Mac с Intel. В [релизах проекта](https://github.com/Kotumbaa/vasyan/releases) готовых пакетов для них пока нет. Перед упаковкой проверьте наличие указанных иконок в `build/`. [Подробности и команды](../liner-desktop/README.md#building).

## Android

Нужны JDK 17 и Android SDK Platform 35. Откройте `liner-android/` в Android Studio или укажите путь к SDK через `ANDROID_HOME`.

```sh
cd liner-android
sh gradlew testDebugUnitTest assembleDebug
```

В PowerShell используйте `.\gradlew.bat testDebugUnitTest assembleDebug`. Результат — `app/build/outputs/apk/debug/app-debug.apk`. Минимальная версия устройства — Android 8.0 (API 26).

## Worker и локальная база

```sh
cd liner-worker
npm ci
npm run typecheck
npm run db:migrate:local
npm run dev
```

В другом терминале проверьте `curl http://localhost:8787/health`. В ответе должны быть `"ok": true` и `"service": "liner-worker"`. Схема применяется к локальной D1. Интеграции с внешними каталогами и Workers AI могут требовать доступа к сети и сервисам Cloudflare.

- **Desktop** — укажите `VITE_API_URL=http://localhost:8787` в `liner-desktop/.env.local` и перезапустите `pnpm dev`.
- **Эмулятор Android** — в `liner-android/` выполните `sh gradlew -Pliner.apiBaseUrl=http://10.0.2.2:8787 assembleDebug`. Значение из `gradle.properties` имеет приоритет над `local.properties`, поэтому адрес задаётся флагом.
- **Секреты** для разработки храните в `liner-worker/.dev.vars`. Не добавляйте в Git этот файл, локальную базу, ключи подписи или собранные приложения.

## LAN Connect

Если телефон не видит компьютер, проверьте, что оба клиента открыты, используют один сервер и один аккаунт. Подключите устройства к одной доверенной сети без изоляции клиентов. Гостевой Wi-Fi часто блокирует связь между устройствами.

Для обнаружения используется UDP 45788, для управления — WebSocket по TCP 45789. На Mac проверьте разрешение Vasyan на доступ к локальной сети. Проброс портов в интернет не требуется.

## iPhone

[Проект SwiftUI и проверки на устройстве](../liner-ios/README.md) требуют Xcode на Mac. Для локальной установки выберите свою команду подписи.

В iOS 0.7.0 обычное воспроизведение использует AVPlayer. Для эквалайзера, изменения тона и реверберации Player переключает готовый файл на AVAudioEngine с той же позиции. AudioCache хранит ограниченный набор автоматически загруженных треков отдельно от пользовательских загрузок. В README для iPhone перечислены тесты API, правил LAN, аудиокэша и дополнительный тест обработки сигнала.

Тесты для iPhone также проверяют выбор полос и шаг вертикального эквалайзера, фильтр общего поиска, отказы отдельных каталогов, разбор публичных страниц SoundCloud, миграцию настройки истории, персональные миксы, исключения волны и соответствие ID устройства при подключении.

В версии 0.7.0 адрес API задан в `Worker.host`. Проверки `WorkerTests` охватывают лирику, варианты LAN, порядок избранного, пополнение волны и сравнение версий. `AudioTests` проверяет подбор записи, резервный источник, истечение ссылок и совместимость с прежним кэшем. Команды запуска приведены в [инструкции для iPhone](../liner-ios/README.md#проверки-на-mac).

Перед выпуском поднимите `MARKETING_VERSION` и `CURRENT_PROJECT_VERSION` в конфигурациях Debug и Release. Ручная проверка обновлений читает настройки Release из публичной ветки `ios-native`. Не добавляйте в Git локальную команду подписи, профили или IPA.

### Сборка и выпуск iOS

Запустите `bash liner-ios/ci.sh` на Mac с Xcode 26.1 или новее. Три набора тестов Swift, сборка Release и проверка пакета выполняются также в [GitHub Actions](../.github/workflows/ios.yml) при push и pull request в ios-native. IPA и SHA-256 находятся в `liner-ios/build/unsigned/`. Артефакт vasyan-ios доступен 14 дней.

Для публикации после успешной проверки отправьте тег `ios-vX.Y.Z` на коммит из ios-native с соответствующей версией. Тег использует готовый артефакт успешного push в ios-native с тем же SHA. Если сборка ещё идёт, дождитесь результата и повторите задачу публикации. Если срок хранения истёк, повторите и сборку ветки. Только задача публикации получает право записи. Она сверяет коммит, тег и SHA-256 и создаёт предварительный релиз, сохраняя прежний Latest.
