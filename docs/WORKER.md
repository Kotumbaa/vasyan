# `liner-worker` — Бэкенд (Cloudflare Workers + D1 + Workers AI)

Production URL: `https://vasyan-worker.vasyan.workers.dev` (лимит Cloudflare Workers: `100k req/day`).

`GET /health` возвращает `playbackSnapshots: true`, когда Worker объединяет промежуточные события одного прослушивания в одну запись истории. По этому полю можно проверить публикацию серверных изменений для Windows 0.3.0.

D1 Database: `liner-db` (`database_id = "da54d369-1579-47ef-9fce-d0110fbde605"`). Секреты: `JWT_SECRET`, `LASTFM_API_KEY`.

## Структура `liner-worker/`

```text
liner-worker\
├── wrangler.toml                 # Конфиг воркера, D1 (liner-db), AI binding
├── schema.sql                    # Таблицы D1: users, refresh_tokens, liked_tracks, playlists, playlist_items, playback_history, track_loudness
└── src\
    ├── index.ts                  # HTTP/SSE маршрутизатор, ленивая проверка auth и CORS
    ├── auth.ts                   # Challenge, register/login (PBKDF2 100k), refresh, /v1/me, /v1/users/me
    ├── catalog.ts                # YouTube Music WEB_REMIX поиск, треки/артисты/альбомы/плейлисты (аватарки артистов из Spotify), /v1/explore/popular
    ├── spotifyCatalog.ts         # Поиск и метаданные Spotify (Pathfinder + TOTP, авто-ретрай 401/403, sp:artist/album/playlist:*)
    ├── spotifyImport.ts          # Импорт плейлистов/библиотеки Spotify (до 2000 треков)
    ├── library.ts                # Лайки, пользовательские плейлисты, playback events & history
    ├── recommendations.ts        # HTTP-роутер и логика Daily Mixes (Workers AI + k-means + llama-3.1-8b) + Моя волна + Last.fm
    ├── lyrics.ts                 # Поиск и SSE-стриминг текстов (LRCLIB, метаданные через catalog.ts)
    ├── streamProxy.ts            # Аудио-релей через SoundCloud progressive/HLS (/v1/stream/{resolve,play,play.m3u8,seg,loudness})
    ├── http.ts                   # JSON/SSE ответы, валидация, обработка ошибок
    ├── types.ts                  # Env и общие доменные типы
    └── utils\
        ├── crypto.ts             # PBKDF2, SHA-256, Base64URL, timingSafeEqual, JWT (HS256)
        ├── json.ts               # Безопасная навигация по JSON (asRecord, asArray, recordAt, walkRecords, findFirst)
        └── track.ts              # Нормализация/парсинг Track snapshot'ов и clampLimit
```

## Auth, валидация и D1
- Пароли хэшируются **PBKDF2 (100k итераций)** на воркере (`src/utils/crypto.ts`); в `ENVIRONMENT=production` отсутствие `JWT_SECRET` бросает ошибку вместо fallback-секрета.
- **Ленивая загрузка auth (`index.ts`):** `routeNeedsAuth()` пропускает `SELECT * FROM users` на публичных, стрим- и поисковых маршрутах. В `500 INTERNAL_ERROR` внутренние сообщения ошибок не утекают в клиентский JSON (пишутся в `console.error`).
- **Критический инвариант `/v1/auth/refresh`:** Никогда не делать деструктивный отзыв `refresh_tokens` при обновлении access-токена — параллельные запросы или сетевой сбой разлогинят клиента.
- `AuthSession.expiresAt` всегда отдаётся в **миллисекундах** (`accessExpSec * 1000`) как в `issueSession`, так и в `/v1/auth/refresh`.
- Валидация JSON и URL-параметров идёт через `readJsonObject`, `readOptionalString`, `readOptionalNullableString` и `safeDecodeURIComponent` (`src/http.ts`) — невалидный JSON или битый `%`-encoding возвращают `400 BAD_REQUEST` вместо `500`.
- `GET /v1/me/playlists` агрегирует счётчики и до 4 обложек за 2 батч-запроса D1 (`LEFT JOIN` + `ROW_NUMBER() OVER (PARTITION BY ...)`), без N+1. Добавление/удаление треков в плейлист (`library.ts`) выполняется атомарно через `env.DB.batch()` (массовый импорт — чанками по 100).
- **Лайки (`library.ts`):** `PUT /v1/me/library/tracks/:id` принимает опциональный `likedAt` (ISO-строка), а `POST /v1/me/library/tracks` (`{ tracks, preserveOrder = true }`) массово добавляет треки в `liked_tracks` чанками по 100, расставляя убывающие `liked_at` (`baseMs - i`), чтобы при `ORDER BY liked_at DESC` сохранялся исходный порядок плейлиста.

## SoundCloud Stream Relay (`streamProxy.ts`) и громкость
- Прямые запросы YouTube с IP Cloudflare дают `LOGIN_REQUIRED`, поэтому воспроизведение резолвится через `/v1/stream/{resolve,play,play.m3u8,seg}` (SoundCloud progressive/HLS).
- Для `sc:<id>` релей запрашивает конкретную публикацию. В остальных случаях он рассматривает до 25 результатов. Автоматический подбор требует совпадения нормализованного названия с учётом версии, совпадения исполнителя в данных издателя или аккаунта и разницы длительности до 5 секунд. Среди подходящих результатов приоритет у данных издателя и подтверждённых аккаунтов исполнителя. Если подходящих полных записей нет, релей возвращает `STREAM_UNAVAILABLE`.
- `/v1/stream/resolve` возвращает `recordingId` и `durationMs`. Ссылка воспроизведения указывает на выбранный `sc:<id>`, поэтому даже при промахе кэша релей запрашивает ту же публикацию. Ключ поискового кэша включает исходный ID, метаданные и ожидаемую длительность. Запросы к SoundCloud ограничены по времени (10 секунд для API и HLS-плейлиста, 15 секунд для сегментов и аудио).
- `/v1/catalog/search?type=track&source=youtube` использует поиск песен YouTube Music и исключает результаты, помеченные как видео. Альтернативные ID песен остаются в выдаче для проверки клиентом.
- `POST /v1/stream/loudness` сохраняет `loudnessDb` в D1 (`track_loudness`), а `GET /v1/stream/resolve` возвращает сохранённое значение клиентам.

## Рекомендации (`recommendations.ts`)
- Выделены в собственный sub-router `handleRecommendationsRequest` (подключён в `index.ts`).
- **Daily Mixes:** Workers AI (`@cf/baai/bge-small-en-v1.5` + k-means + `@cf/meta/llama-3.1-8b-instruct-fast`) + Last.fm теги и похожие треки + YouTube Music Radio; реранжирование кластеров, эмбеддинги и генерация названий выполняются параллельно через `Promise.all`.
- **Моя волна (`POST/GET /v1/me/recommendations/wave`):** принимает `{ vibe?: "all" | "favorite" | "discover" | "energy" | "calm", excludeIds?: string[], limit?: number }` и использует гибрид **UCT/UCB1 + Thompson Sampling (Beta)** поверх `liked_tracks` (`LIMIT 200`) и `playback_history` (`LIMIT 200` — `completion_rate`, `completed`, `skipped`, `loop_count`): для каждого артиста считаются $(\alpha_a, \beta_a, n_a)$, коэффициент exploration $c$ зависит от вайба (`favorite = 0.25`, `all = 0.85`, `energy/calm = 1.15`, `discover = 2.0`), выбираются сиды (с резолвом `sp:`/`sc:` при нехватке YouTube-сидов) и ранжируются кандидаты перед разнесением по артистам (`spreadByArtist`).

### Поиск записей (#9)

Прямая ссылка имеет приоритет над фильтром источника. Для Spotify используем тот же `sp:<id>`, что и в каталоге. При отсутствии ID внутри сборника запасной ключ включает ID сборника и индекс. В `src/recordings.ts` запись без длительности уступает место первой измеренной версии. Другие версии с разницей более 12 секунд сохраняются. Локальные проверки с подменой ответов провайдеров — `node --test test/*.test.mjs` из `vasyan-worker` (Node 24).

### Подбор текста (#7)

Для `/get` и `/search` LRCLIB сравниваются нормализованные названия, основной исполнитель и маркеры версии по границам слов. Например, «Alive» не совпадает с «Alive Again» или «Alive (Live)». Расхождение длительности более 5 секунд снижает оценку, а пометка instrumental у такой записи не останавливает поиск. При расхождении более 8 секунд допускается только обычный текст. Если точный запрос вернул статичный текст, проверяем поиск на наличие синхронизированного варианта, сохраняя исходный текст при сбое поиска.

### История и персонализация (#8)

- Обновить Worker до распространения нового клиента. Прежняя версия создаёт отдельную запись на каждое событие. Новый обработчик `POST /v1/me/playback/events` обновляет одну строку по сочетанию пользователя, `playbackSessionId`, `listeningSessionId` и `trackId`. Время и счётчики накопительные. Поздние события не перезаписывают завершение и пропуск. Миграция D1 не нужна, прежние записи сохраняются.
- `POST /v1/me/recommendations/wave` принимает `exploration` от 0 до 1, по умолчанию 0,5. Лайки и история отбираются по авторизованному пользователю. Пустое начало прослушивания не влияет на подборку. Если нет персональных кандидатов, возвращается HTTP 503 с кодом `WAVE_UNAVAILABLE`. Резервные популярные треки для «Волны» отключены.
- Локальная проверка — `node --test test/wave.test.mjs` на Node 24. Тесты используют схему D1 в SQLite в памяти и подменяют внешние запросы.
- Для «Волны» из выдачи исключаются треки из последних десяти прослушиваний аккаунта за 30 минут. Они сохраняют влияние на выбор похожей музыки. Ограничение дополняет `excludeIds` клиента и действует после перезапуска и на других устройствах.
- Обновляйте Worker до распространения Windows-клиента с отправкой промежуточного прогресса. Старый обработчик сохраняет каждое событие отдельной строкой.

## Тестовый стенд на Railway (Node.js + `node:sqlite`)

Основной продакшен остаётся на Cloudflare Workers (`https://vasyan-worker.vasyan.workers.dev`). Параллельно поднят тестовый стенд на Railway без изменения бизнес-логики воркера:

- **URL:** `https://vasyan-worker-production.up.railway.app` (проект `vasyan-worker-test`, регион `ams`, сервис `vasyan-worker`, volume `vasyan-sqlite-data` `500 MB` на `/data`).
- **Адаптер:** `vasyan-worker/railway/server.mjs` запускает собранный `esbuild`-бандл `dist/worker.mjs` поверх Node 24 HTTP-сервера. Поддерживает два режима БД:
  - **Общая Cloudflare D1 (REST API, `railway/d1-http.mjs`):** если заданы все три переменные `CF_ACCOUNT_ID`, `CF_D1_DATABASE_ID` и `CF_API_TOKEN` (узкий токен с правом `D1 Edit`), Railway работает напрямую с той же D1 (`liner-db`), что и продакшен Worker — без конфликтов и рассинхрона. При задании лишь части переменных сервер завершается с ошибкой (защита от случайной записи в локальный SQLite).
  - **Локальный `node:sqlite` (fallback):** если `CF_*` переменные не заданы, используется `DB_PATH` (`PRAGMA journal_mode = WAL`, `foreign_keys = ON`, авто-инициализация `schema.sql`).
  Оба режима реализуют `D1Database` (`prepare`/`bind`/`first`/`all`/`run`/`raw`/`batch`/`exec`), стриминг аудио/SSE, `Set-Cookie` и заголовки `x-forwarded-proto`/`x-forwarded-host`. `env.AI` не подключается — рекомендации корректно деградируют до кластеризации по артистам.
- **Контейнер и скрипты:** `vasyan-worker/Dockerfile` (`node:24-slim`, multi-stage, копирует `railway/server.mjs` и `railway/d1-http.mjs`), `vasyan-worker/.dockerignore`, `npm run build:node` / `npm run start:node`.
- **Переменные окружения:** `PORT=8787`, `ENVIRONMENT=production`, `JWT_SECRET`, `CF_ACCOUNT_ID` + `CF_D1_DATABASE_ID` + `CF_API_TOKEN` (для общей D1) или `DB_PATH=/data/liner-db.sqlite` (для локального SQLite), опционально `LASTFM_API_KEY`, `EDGE_KEY`. Для переключения клиентов `Cloudflare ↔ Railway` без повторного входа достаточно задать одинаковый `JWT_SECRET`.
- **Деплой из CLI:** `railway up ./vasyan-worker --path-as-root -p 42d71735-6646-4f4c-bea5-2a83226baa6b -e bf8c8421-a32a-4121-b820-d505ddb522c8 -s b8cd5b50-92fd-4da8-b216-3c06fa095729 --ci`. (GitHub-автодеплой заработает после выдачи доступа Railway GitHub App к `Kotumbaa/vasyan`.)
- **Проверка с клиентами:** Android — `.\gradlew.bat assembleDebug "-Pliner.apiBaseUrl=https://vasyan-worker-production.up.railway.app"`. Desktop (API + обложки `/v1/cover` + SoundCloud-релей через Railway; YouTube напрямую с ПК с авто-fallback на серверный SC-релей) — `$env:VASYAN_API_BASE_URL="https://vasyan-worker-production.up.railway.app"; $env:VASYAN_SERVER_PROXY_ALL="1"; cargo build --release -p vasyan-gpui`.
- **Прокси обложек (`GET /v1/cover?u=...`, `streamProxy.ts`):** принимает только `https:` с белым списком CDN-хостов YouTube/SoundCloud/Spotify (включая проверку каждого редиректа), требует `content-type: image/*`, лимит `10 MB`, `Cache-Control: public, max-age=604800`.
- **Почему YouTube-аудио не проксируется через Railway:** с datacenter-IP (`ams`) `VISIONOS`/`ANDROID_VR` получают `LOGIN_REQUIRED`, а `IOS`/`ANDROID` без PO-token жёстко режутся YouTube на первом `1 MiB` (`HTTP 403` на `bytes >= 1048576` и на запросы без `Range`), поэтому YouTube-потоки остаются прямыми на клиенте с fallback на SoundCloud-релей сервера.


## Исполнители SoundCloud

Поиск по исполнителям и общий поиск включают профили SoundCloud с ID `sc:user:<число>`. Маршрут `GET /v1/catalog/artists/sc%3Auser%3A42` получает профиль и первую страницу из 100 загрузок пользователя параллельно. Он возвращает доступные треки с совпадающим ID владельца без повторов и не обращается к YouTube Music. Профили SoundCloud сохраняют собственный аватар, даже если в Spotify есть тёзка.

### Суточный чарт «Сейчас слушают»

Запрос `GET /v1/explore/popular?window=24h&limit=30` считает события истории за последние 24 часа. При равном числе прослушиваний выше идёт более свежая запись, затем учитываются уникальные слушатели и ID. Для `24h` и `1d` пустые места остаются пустыми. Остальные периоды сохраняют прежнюю сортировку и дополнение рейтинга.
