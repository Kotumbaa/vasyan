# Shared LAN Connect Protocol (Desktop ↔ Android и iPhone)

Синхронизация воспроизведения и удалённое управление работают **строго по локальной сети**:

- **UDP Discovery (`45788`):**
  - Android шлёт `"VASYAN_DISCOVER"` broadcast только при наличии локальной сети (`TRANSPORT_WIFI` / `TRANSPORT_ETHERNET` в `LanConnectManager.isLocalLanAvailable()`, на мобильной сети и в фоне спит, не тратя CPU).
  - Desktop (`vasyan-core::lan_connect`) слушает `0.0.0.0:45788` и отвечает `{ "type": "vasyan-connect-beacon", "deviceId", "deviceName", "userId", "wsPort": 45789 }`.
- **WebSocket Server (Desktop `0.0.0.0:45789`):**
  - `hello`: `{ "type": "hello", "deviceId", "deviceName", "platform": "android" | "ios" | "desktop", "userId" }` (`4001` при несовпадении `userId`). В `electron/lan-connect.ts` и `vasyan-core::lan_connect` `remoteStates` всегда индексируется по `peer.deviceId`, а `sendCommand` валидирует список разрешённых действий.
  - `state`: `{ "type": "state", "deviceId", "deviceName", "platform", "isPlaying", "positionMs", "durationMs", "updatedAt", "track": { "id", "title", "artist", "coverUrl", "durationMs" } | null }`.
  - `command`: `{ "type": "command", "targetDeviceId"?, "action": "play" | "pause" | "toggle" | "next" | "prev" | "seek" | "handoff" | "setVolume", "positionMs"?, "track"?, "volume"? }`.
- **Инварианты Inverted Master–Slave:**
  - *Slave* — устройство с активным локальным аудио; *Master* — удалённый контроллер.
  - Сохранять `2500 ms` local-claim grace window против гонок состояний при перехвате воспроизведения (`playLocal()` и `togglePlayPause()` в `PlayerController.kt` вызывают `onLocalPlaybackClaimed()`).
  - В `LanConnectManager.kt` обработка входящего `"state"` выполняется на `Dispatchers.Main.immediate`, а `handoffToPhone()` сначала запускает локальное воспроизведение (`playSingle`), после чего шлёт `"handoff"` и актуальный `state`.
  - На Android в удалённом режиме (`RemoteMediaPlayer`) `LinerPlaybackService` удерживает `RemoteMediaPlayer` привязанным к `MediaSession` даже на паузе, чтобы работали системное уведомление, экран блокировки и аппаратные кнопки громкости.

## iPhone

В iOS 0.6.0 экран устройств при открытии слушает UDP 45788 в течение 8 секунд. Приложение отправляет `VASYAN_DISCOVER` и прежний `LINER_DISCOVER` на последний успешно подключённый адрес этого аккаунта и на адреса, явно объявленные через Bonjour как _vasyan._tcp. Для показа в списке требуются частный IPv4, ответ с ID текущего пользователя и портом 45789. Соединение открывается после выбора компьютера. В фоне поиск прекращается.

Новый клиент на Rust отвечает `vasyan-connect-beacon`. Архивный Electron рассылает `liner-connect-beacon`. iPhone проверяет обе версии одинаково. В сообщениях `state`, `seek` и `handoff` время передаётся в целых миллисекундах, как ожидает Rust. Если iPhone их не получает, используйте IPv4 вручную. На Mac можно дополнительно объявить открытый Electron в доверенной локальной сети. Команда действует до Ctrl+C.

~~~sh
dns-sd -R Vasyan _vasyan._tcp local. 45789
~~~

Режим пульта учитывает isSlave или isPlaying компьютера, занятость телефона и 2,5 секунды после перехвата. Пульт маршрутизирует системные команды при активной сессии. Отдельного фонового сервиса нет. Передача команд и треков по WebSocket остаётся незашифрованной.

Для найденного либо сохранённого компьютера значение deviceId в hello должно совпасть с выбранным устройством. До принятия hello команды игнорируются. Команда «Забыть прошлое подключение» удаляет сохранённые имя, адрес и ID для текущего пользователя. При ручном вводе IP первое подключение требует совпадения userId, платформы desktop и непустого deviceId.

Аккаунт фильтрует список устройств. Проверка идентификаторов помогает избежать случайного подключения к другому компьютеру, но криптографического подтверждения здесь нет. Автоматического подключения без выбора пользователя и маршрутизации команд через интернет нет. Сервер Vasyan не участвует в обмене командами.
