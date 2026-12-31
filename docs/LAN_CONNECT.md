# Shared LAN Connect Protocol (Desktop ↔ Android, Zero Cloud)

Синхронизация воспроизведения и удалённое управление работают **строго по локальной сети**:

- **UDP Discovery (`45788`):**
  - Android шлёт `"VASYAN_DISCOVER"` broadcast только при наличии локальной сети (`TRANSPORT_WIFI` / `TRANSPORT_ETHERNET` в `LanConnectManager.isLocalLanAvailable()`, на мобильной сети и в фоне спит, не тратя CPU).
  - Desktop (`electron/lan-connect.ts` в Electron и `vasyan-core::lan_connect` в Rust / `vasyan-gpui`) слушает `0.0.0.0:45788` и отвечает `{ "type": "vasyan-connect-beacon", "deviceId", "deviceName", "userId", "wsPort": 45789 }`.
- **WebSocket Server (Desktop `0.0.0.0:45789`):**
  - `hello`: `{ "type": "hello", "deviceId", "deviceName", "platform": "android" | "desktop", "userId" }` (`4001` при несовпадении `userId`). В `electron/lan-connect.ts` и `vasyan-core::lan_connect` `remoteStates` всегда индексируется по `peer.deviceId`, а `sendCommand` валидирует список разрешённых действий.
  - `state`: `{ "type": "state", "deviceId", "deviceName", "platform", "isPlaying", "positionMs", "durationMs", "updatedAt", "track": { "id", "title", "artist", "coverUrl", "durationMs" } | null }`.
  - `command`: `{ "type": "command", "targetDeviceId"?, "action": "play" | "pause" | "toggle" | "next" | "prev" | "seek" | "handoff" | "setVolume", "positionMs"?, "track"?, "volume"? }`.
- **Инварианты Inverted Master–Slave:**
  - *Slave* — устройство с активным локальным аудио; *Master* — удалённый контроллер.
  - Сохранять `2500 ms` local-claim grace window против гонок состояний при перехвате воспроизведения (`playLocal()` и `togglePlayPause()` в `PlayerController.kt` вызывают `onLocalPlaybackClaimed()`).
  - В `LanConnectManager.kt` обработка входящего `"state"` выполняется на `Dispatchers.Main.immediate`, а `handoffToPhone()` сначала запускает локальное воспроизведение (`playSingle`), после чего шлёт `"handoff"` и актуальный `state`.
  - На Android в удалённом режиме (`RemoteMediaPlayer`) `VasyanPlaybackService` удерживает `RemoteMediaPlayer` привязанным к `MediaSession` даже на паузе, чтобы работали системное уведомление, экран блокировки и аппаратные кнопки громкости.

### Подтверждение передачи между iPhone и Mac

Начиная с iOS 1.0.0 и macOS 0.3.4 клиенты объявляют `supportsHandoffAck` в состоянии. При передаче команда содержит `handoffId`. Принимающее устройство возвращает его в состоянии при запуске нужного трека после буферизации. Отправитель проверяет ID передачи, ID записи, активное соединение и срок 30 секунд перед паузой. Старые клиенты без признака поддержки используют прежний порядок действий.

Передаётся до 500 записей без локальных файлов. `startIndex` вычисляется после фильтрации, чтобы сохранить текущее вхождение повторяющейся песни. Для длинной очереди приоритет имеют текущая и следующие записи.

### Обнаружение Mac с iPhone

Когда пользователь вошёл в аккаунт и WebSocket слушает TCP 45789, macOS публикует сервис `_vasyan._tcp.local.` через Bonjour. При выходе из аккаунта регистрация снимается. TXT-запись с идентификаторами не публикуется. Исходный протокол UDP остаётся доступен.

iPhone ищет сервис восемь секунд и проверяет найденный частный IPv4 по UDP 45788. Повторный запрос возможен до трёх раз с интервалом в секунду. В список попадают только устройства с ответом для текущего аккаунта. WebSocket открывается после выбора устройства. Для диагностики сборка с флагом `LAN_DIAGNOSTICS` и переменной запуска `VASYAN_CHECK_LAN=1` проверяет поиск без сохранённого IP. В `Library/Caches/discovery-check.txt` остаются время, счётчики и возможная ошибка поиска.
