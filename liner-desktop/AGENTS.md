# AGENTS.md — `liner-desktop`

Electron + React + TypeScript + Vite desktop client branded **vasyan** (internal package `@liner/client`, `executableName: "liner"`).

## Key Files
- `.env` — Sets `VITE_API_URL=https://liner-worker.vasyan.workers.dev`.
- `package.json` — Scripts (`dev`, `build`, `test`, `electron:build:win`) and `electron-builder` config (`productName: "vasyan"`, `vasyan-Setup-${version}.${ext}`).
- `electron/main.ts` — Main process; `BundleManager` remote bundle loading is disabled so packaged builds always load local `dist/index.html`. Wires `LanConnectManager`.
- `electron/preload.ts` — Exposes `window.linerElectron` (including `lanConnect` IPC).
- `electron/lan-connect.ts` — UDP `45788` beacon/discovery + `ws` WebSocket server on `0.0.0.0:45789` (verifies `userId`, relays `state` & `command`).
- `electron/edge-headers.ts`, `electron/auth-session-store.ts` — Edge header & Electron session persistence (`%APPDATA%\liner`).
- `src/shared/api/baseUrl.ts` — `DEFAULT_PRIMARY_API = "https://liner-worker.vasyan.workers.dev"`.
- `src/shared/api/api.ts` — REST/SSE client for `liner-worker`.
- `src/shared/youtube/innertube/chunkedAudioDownload.ts` — 4-thread `1 MB` `?range=start-end` YouTube audio downloader.
- `src/features/player/lan/` (`lanConnectStore.ts`, `useLanConnectSync.ts`) — Renderer state sync & remote command handling.
- `src/features/player/ui/LanConnectBanner.tsx` & `src/features/navigation/ui/AppFrame.tsx` — Renders remote Android playback banner above `MiniPlayer`.

## Commands
- Typecheck & Vite build: `npx --yes pnpm exec tsc -b; npx --yes pnpm exec vite build`
- Windows installer & unpacked `.exe` (close running `liner.exe` first!):
  `npx --yes pnpm electron:build:win`
  Outputs: `release/vasyan-Setup-0.2.12.exe` and `release/win-unpacked/liner.exe`.
