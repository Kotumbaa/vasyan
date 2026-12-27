# How Vasyan connects your devices

[Overview and downloads](../README.md) · [Build and test](DEVELOPMENT.md) · [Project conventions](../AGENTS.md)

## 1. Data flow

The desktop, iPhone and Android clients share an account and library through the Worker. Playback commands travel directly between devices on the local network. An audio stream can go straight to a client or through the Worker relay.

```mermaid
flowchart TD
    D["Windows / macOS · Rust + GPUI"] <-->|LAN Connect| A["Android · Media3"]
    D <-->|Bonjour + LAN Connect| I["iPhone · SwiftUI"]
    I -->|HTTPS| W
    D -->|HTTPS| W["Vasyan Worker"]
    A -->|HTTPS| W
    W <--> DB["D1 · Account and library"]
    W --> C["YouTube Music · Spotify catalog"]
    W --> L["LRCLIB · Lyrics"]
    W --> S["SoundCloud · Audio relay"]
```

The diagram shows the shared backend and LAN link. The clients also make direct requests to media providers. Spotify import brings in track metadata, and playback depends on finding an available audio source.

The iPhone client in `vasyan-ios` uses SwiftUI, AVFoundation and URLSession. The desktop client in `vasyan-desktop` uses GPUI and the Rust core shared with Android. Each platform has its own release tags. [Downloads](../README.md#скачать)

---

## 2. Backend (`vasyan-worker`)
- **Hosting:** Cloudflare Workers + Cloudflare D1 (`DB`, region `EEUR`) + Workers AI (`AI` binding).
- **Auth & Edge:**
  - `POST /v1/auth/challenge` returns `mode: "off"` and `turnstile.mode: "off"` so clients do not require PoW or Cloudflare Turnstile.
  - Registration and login use PBKDF2 for passwords. `POST /v1/auth/register`, `POST /v1/auth/login` and `POST /v1/auth/refresh` return a session with an HMAC-SHA256 access token. `GET /v1/auth/username-available` checks name availability. `/v1/auth/refresh` is non-destructive (does not revoke refresh tokens).
  - `GET /v1/me`, `GET /v1/users/me`, `GET /v1/edge/key` satisfy client session initialization.
- **Library, Sync & Recommendations (D1 SQLite + Workers AI):**
  - `GET /v1/me/library/tracks` lists liked tracks. `PUT` and `DELETE` use `/v1/me/library/tracks/:id` to add or remove a like.
  - `GET/POST /v1/me/playlists`, `GET/PATCH/DELETE /v1/me/playlists/:id`, single or bulk track insertion and per-item removal — user playlists.
  - `POST /v1/me/playback/events`, `GET /v1/me/history` — playback history.
  - `GET /v1/me/recommendations/daily-mixes` (`src/recommendations.ts`) — personalized Daily Mixes using Workers AI (`@cf/baai/bge-small-en-v1.5`, k-means clustering, `@cf/meta/llama-3.1-8b-instruct-fast`), Last.fm tags/similar tracks, YouTube radio, and `daily_mix_cache`.
  - `GET/POST /v1/me/recommendations/wave` returns a batch for «Моя волна». Clients send a mood and recently queued IDs when refilling the queue.
  - Stubs for desktop compatibility: `/v1/me/library/artists`, `/v1/tracks/:id/ambient`, `/v1/presence/heartbeat`.
- **Catalog, Spotify Import, Lyrics & Stream Relay:**
  - `src/catalog.ts`: proxies search, track/artist/album/playlist details, and `/v1/explore/popular` via YouTube Music InnerTube (`WEB_REMIX`), plus Spotify catalog dispatch (`source=spotify`, `sp:*`).
  - `src/spotifyCatalog.ts` & `src/spotifyImport.ts`: Spotify Pathfinder + TOTP guest session for catalog metadata and playlist/album/track import (`/v1/catalog/import/spotify`, up to 2000 tracks).
  - `src/lyrics.ts`: fetches/streams synced and plain lyrics from LRCLIB (`https://lrclib.net/api/get` & `/api/search`) via SSE (`text/event-stream`).
  - `src/streamProxy.ts`: SoundCloud audio relay (`/v1/stream/resolve`, `/v1/stream/play`, `/v1/stream/play.m3u8`, `/v1/stream/seg`) for `sp:*`/`sc:*` tracks and YouTube fallbacks.

---

## 3. Archived Electron Client (`vasyan-desktop`)
- **Main process (`electron/main.ts`):**
  - Packaged clients load the bundled `dist/index.html`. The separate Electron updater checks for app updates. An update check does not guarantee that a signed update is available.
  - Hosts `LanConnectManager` (`electron/lan-connect.ts`) and exposes `window.vasyanElectron.lanConnect` via `electron/preload.ts`.
- **Renderer (`src/`):**
  - `src/shared/api/baseUrl.ts`: `DEFAULT_PRIMARY_API` is `https://vasyan-worker.vasyan.workers.dev` (overridable via `VITE_API_URL` in `.env`).
  - `src/features/player/lan/useLanConnectSync.ts` & `lanConnectStore.ts`: publishes desktop playback state (`state` every ~1s while playing + on changes) and executes incoming remote commands.
  - `src/features/navigation/ui/AppFrame.tsx`: renders `<LanConnectBanner />` directly above `<MiniPlayer />` so remote Android playback controls are visible even when no local track is loaded on PC.

---

## 4. Android Client (`vasyan-android`)
- **Networking (`:core:network`):**
  - `VasyanApiClient.kt` targets `BuildConfig.VASYAN_API_BASE_URL` (configured in `gradle.properties` / `app/build.gradle.kts`).
  - `InnertubeClient.kt` resolves direct `*.googlevideo.com` audio stream URLs locally on the device.
- **Audio Playback, 4-Thread Streaming & Disk Cache (`:app/playback`):**
  - `PlayerController.kt`: caches `ResolvedAudioStream` in memory (`streamCache`) by `track.id` until `expiresAt` so skipping back to recent tracks avoids redundant InnerTube calls. Sets `MediaItem.setCustomCacheKey("track_${track.id}")`.
  - `VasyanPlaybackService.kt`: configures `DefaultLoadControl` (`500 ms` playback buffer, `1000 ms` rebuffer) and wraps `ChunkedGoogleVideoDataSource.Factory()` inside Media3 `CacheDataSource.Factory` backed by a `512 MB` `SimpleCache` (`cacheDir/audio_cache`).
  - `ChunkedGoogleVideoDataSource.kt`: splits `*.googlevideo.com` streams into `512 KB` `&range=start-end` HTTP requests with a **4-thread concurrent prefetch window** (`PREFETCH_CONCURRENCY = 4`), matching `vasyan-desktop`'s `chunkedAudioDownload.ts`.
- **LAN Connect (`:app/playback` & `:app/ui`):**
  - `LanConnectManager.kt`: discovers Desktop over UDP `45788`, connects via OkHttp WebSocket to `ws://<peerIp>:45789`, exchanges `hello`/`state`/`command`, and supports `"Play on Phone"` handoff.
  - `network_security_config.xml`: permits cleartext `ws://` for LAN IPs.
  - `MiniPlayerBar.kt` + `VasyanApp.kt` + `NowPlayingScreen.kt`: display `RemotePlayerBanner` and LAN Connect handoff controls.
- **UI & Theme:**
  - Atmospheric Monochrome Glass theme (see root `AGENTS.md` §6: `BgCanvas = 0xFF0D0F14`, no `#000000`, no visible `1.dp` borders, `SfProFamily`, unified `LocalAppHazeState`, 100% Russian UI).
