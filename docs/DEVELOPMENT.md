# Сборка и разработка

[Главная и готовые сборки](../README.md) · [Архитектура](ARCHITECTURE.md)

Для работы над одним клиентом достаточно установить его зависимости. По умолчанию клиенты подключаются к серверу Vasyan. Для разработки с тестовыми данными можно запустить Worker отдельно.

```sh
git clone https://github.com/Kotumbaa/vasyan.git
cd vasyan
```

Каждый раздел начинается в корне репозитория, если не указано иное.

## GitHub Actions

В [Actions](https://github.com/Kotumbaa/vasyan/actions) выберите нужную платформу и нажмите **Run workflow** для разовой проверки. При изменениях кода в `main` и в запросах на слияние запускаются проверки соответствующего компонента.

| Workflow | Что проверяет | Что публикует |
| --- | --- | --- |
| [iOS](../.github/workflows/ios.yml) | Тесты Swift и сборка для iPhone | Неподписанный IPA и SHA-256. Релиз только при отправке тега `ios-vX.Y.Z` из истории `main`. |
| [macOS](../.github/workflows/macos.yml) | Rust, подпись, упаковка и проверка установщиком | ZIP для Apple Silicon и SHA-256. Релиз только при отправке тега `macos-v<версия>`. |
| [Windows](../.github/workflows/windows.yml) | Тесты ядра, сборка GPUI и проверка x64 | EXE, ZIP и SHA-256 в артефактах запуска. Релиз создаётся вручную. |
| [Worker](../.github/workflows/worker.yml) | Проверка типов и тесты на Node.js 24 | Деплой в Cloudflare после успешных проверок при изменениях в `vasyan-worker/` на `main`. |

Для проверки Worker вручную оставьте **deploy** выключенным. Для публикации выберите `main` и включите **deploy**. Правки одного лишь `worker.yml` не запускают деплой. В запросах на слияние секреты Cloudflare шагу публикации не передаются.

## iPhone

Откройте `vasyan-ios/Vasyan.xcodeproj` в Xcode 26.1+ или выполните `bash vasyan-ios/ci.sh` на Mac. [Установка и подпись IPA](../vasyan-ios/README.md).

Перед выпуском обновите `MARKETING_VERSION` и `CURRENT_PROJECT_VERSION` в Debug и Release. Проверка обновлений читает конфигурацию Release из `main/vasyan-ios`. Для публикации отправьте тег `ios-vX.Y.Z` на проверенный коммит в `main`. GitHub Actions собирает IPA и проверяет контрольную сумму перед публикацией.

## Настольный клиент

### Mac с Apple Silicon

Версия macOS использует тот же Rust-клиент, что и Windows. Нужны Rust stable для Apple Silicon и инструменты разработчика Apple с libclang. GPUI компилирует Metal при запуске. Убедитесь, что `rustc -vV` показывает `host: aarch64-apple-darwin`.

```sh
cd vasyan-desktop
export MACOSX_DEPLOYMENT_TARGET=13.0
export LIBCLANG_PATH="$(dirname "$(xcrun --find clang)")/../lib"
cargo test --release -p vasyan-core -p vasyan-gpui
cargo run --release -p vasyan-gpui
# После закрытия окна можно собрать архив
bash scripts/package-macos.sh
```

Скрипт собирает `vasyan.app` и упаковывает его в `dist/Vasyan-<версия>-macos-arm64.zip` с контрольной суммой. Подпись ad hoc предназначена для локального тестирования. Локальная сборка не публикуется. В GitHub Actions публикация настроена для тегов `macos-v*` без нотариализации. [Проверки на Mac](MACOS.md).

## Android

Нужны JDK 17 и Android SDK Platform 35. Откройте `vasyan-android/` в Android Studio или укажите путь к SDK через `ANDROID_HOME`.

```sh
cd vasyan-android
sh gradlew testDebugUnitTest assembleDebug
```

В PowerShell используйте `.\gradlew.bat testDebugUnitTest assembleDebug`. Результат — `app/build/outputs/apk/debug/app-debug.apk`. Минимальная версия устройства — Android 8.0 (API 26).

## Worker и локальная база

```sh
cd vasyan-worker
npm ci
npm run typecheck
npm run db:migrate:local
npm run dev
```

В другом терминале проверьте `curl http://localhost:8787/health`. В ответе должны быть `"ok": true` и `"service": "vasyan-worker"`. Схема применяется к локальной D1. Интеграции с внешними каталогами и Workers AI могут требовать доступа к сети и сервисам Cloudflare.

- **Desktop** — запустите `VASYAN_API_BASE_URL=http://localhost:8787 cargo run -p vasyan-gpui` из каталога `vasyan-desktop`.
- **Эмулятор Android** — в `vasyan-android/` выполните `sh gradlew -Pvasyan.apiBaseUrl=http://10.0.2.2:8787 assembleDebug`. Значение из `gradle.properties` имеет приоритет над `local.properties`, поэтому адрес задаётся флагом.
- **Секреты** для разработки храните в `vasyan-worker/.dev.vars`. Не добавляйте в Git этот файл, локальную базу, ключи подписи или собранные приложения.

## LAN Connect

Если телефон не видит компьютер, проверьте, что клиенты открыты, используют один сервер и один аккаунт. Подключите устройства к одной доверенной сети без изоляции клиентов. Гостевой Wi-Fi часто блокирует связь между устройствами.

Для обнаружения используется UDP 45788, для управления — WebSocket по TCP 45789. На Mac проверьте разрешение Vasyan на доступ к локальной сети. Проброс портов в интернет не требуется.
