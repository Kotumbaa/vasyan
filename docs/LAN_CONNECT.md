# Shared LAN Connect Protocol (Desktop ↔ Android, Zero Cloud)

Синхронизация воспроизведения и удалённое управление работают **строго по локальной сети**:

- **UDP Discovery (`45788`):**
  - Android шлёт `"LINER_DISCOVER"` broadcast только при наличии локальной сети (`TRANSPORT_WIFI` / `TRANSPORT_ETHERNET` в `LanConnectManager.isLocalLanAvailable()`, на мобильной сети и в фоне спит, не тратя CPU).
  - Desktop (`electron/lan-connect.ts` в Electron и `vasyan-core::lan_connect` в Rust / `vasyan-gpui`) слушает `0.0.0.0:45788` и отвечает `{ "type": "liner-connect-beacon", "deviceId", "deviceName", "userId", "wsPort": 45789 }`.
- **WebSocket Server (Desktop `0.0.0.0:45789`):**
  - `hello`: `{ "type": "hello", "deviceId", "deviceName", "platform": "android" | "desktop", "userId" }` (`4001` при несовпадении `userId`). В `electron/lan-connect.ts` и `vasyan-core::lan_connect` `remoteStates` всегда индексируется по `peer.deviceId`, а `sendCommand` валидирует список разрешённых действий.
  - `state`: `{ "type": "state", "deviceId", "deviceName", "platform", "isPlaying", "positionMs", "durationMs", "updatedAt", "track": { "id", "title", "artist", "coverUrl", "durationMs" } | null }`.
  - `command`: `{ "type": "command", "targetDeviceId"?, "action": "play" | "pause" | "toggle" | "next" | "prev" | "seek" | "handoff" | "setVolume", "positionMs"?, "track"?, "volume"? }`.
- **Инварианты Inverted Master–Slave:**
  - *Slave* — устройство с активным локальным аудио; *Master* — удалённый контроллер.
  - Сохранять `2500 ms` local-claim grace window против гонок состояний при перехвате воспроизведения (`playLocal()` и `togglePlayPause()` в `PlayerController.kt` вызывают `onLocalPlaybackClaimed()`).
  - В `LanConnectManager.kt` обработка входящего `"state"` выполняется на `Dispatchers.Main.immediate`, а `handoffToPhone()` сначала запускает локальное воспроизведение (`playSingle`), после чего шлёт `"handoff"` и актуальный `state`.
  - На Android в удалённом режиме (`RemoteMediaPlayer`) `LinerPlaybackService` удерживает `RemoteMediaPlayer` привязанным к `MediaSession` даже на паузе, чтобы работали системное уведомление, экран блокировки и аппаратные кнопки громкости.
