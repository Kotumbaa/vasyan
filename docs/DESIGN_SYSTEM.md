# Design System — «Atmospheric Monochrome Glass»

Единый визуальный язык Desktop ([liner-desktop/docs/DESIGN.md](file:///c:/liner_mod/liner-desktop/docs/DESIGN.md)) и Android (`liner-android/.../ui/theme/*`).

## Принципы
1. *Content is the colour* — интерфейс монохромный; цвет задаёт только обложка через `AtmosphericBackdrop` + `CoverAmbientExtractor` (на экранах плейлиста/альбома/артиста градиент обложки заходит под статус-бар и вырез камеры).
2. *Glass, not boxes* — **никаких видимых рамок `1.dp`/`1px`** (`BorderAlpha14/20` = `0x0DFFFFFF`, `BorderAlpha33` = `0x14FFFFFF` — невидимы, разделение идёт тоном заливки и размытием).
3. *Calm motion & SF Pro* — шрифт `SfProFamily` (`sf_pro_regular/medium/semibold/bold`), кривая `CubicBezierEasing(0.22f, 1f, 0.36f, 1f)`, пружины `appleDefaultSpring()` (stiffness `420`, без bounce) и `appleMomentumSpring()` (stiffness `380`, damping `0.82`).

## Токены (`Color.kt` / `Shape.kt` / `Motion.kt`)
- **Холст:** `BgCanvas` / `AmbientBase` / `BgPrimary` = `0xFF0D0F14` (**никогда не `#000000`**), `BgElevated` = `0xFF14171F`, `BgPanel` = `0xFF181C26`.
- **Стекло:** `SurfaceGlass` = `0xEB101218`, `NavBarGlass` = `0xE60D0F14`, `MiniPlayerGlass` = `0xC714161C`.
- **Заливки:** `FillSubtle` `0x0DFFFFFF` (5%), `Fill` `0x12FFFFFF` (7%), `FillHover` `0x1AFFFFFF` (10%), `FillStrong` `0x24FFFFFF` (14%), `HeroGlass` `0x1AFFFFFF`.
- **Текст и акцент:** `TextPrimary` `0xF2FFFFFF` (95%), `TextSecondary` `0x99FFFFFF` (60%), `TextTertiary` `0x73FFFFFF` (45%), `AccentPrimary` `0xF2FFFFFF`, `BtnPrimaryBg` `0xFFFFFFFF`, `BtnPrimaryText` `0xFF0D0F14`.
- **Скругления (`LinerShapes`):** `Tile` `6.dp`, `Control` `8.dp`, `HeroButton` `9.dp`, `HeroCover` `10.dp`, `Item` `12.dp`, `Floating` `14.dp`, `BigArt` `16.dp`, `Panel` `20.dp`, `Pill` `CircleShape`.

## Жёсткие UI/UX-инварианты Android
- **Язык:** 100% русский видимый интерфейс (включая `LoginScreen` с регистрацией); заголовок Home — `vasyan` (не «Главная» и не микс EN/RU).
- **Motion, Reduced Motion и производительность рекомпозиций:**
  - Единый источник анимаций — `LinerMotion` (`EaseOut`, `DURATION_PRESS = 110`, `DURATION_FAST = 140`, `DURATION_LYRICS = 200`, `DURATION_NORMAL = 220`, `DURATION_SHEET = 300`, `DURATION_AMBIENT = 550`, `easeOutTween`, `appleDefaultSpring`, `appleMomentumSpring`, `bounceSpring`, `rubberband`, `projectMomentum`, `Modifier.pressScale`).
  - `LocalReducedMotion` провайдится на уровне `LinerApp` (с живой подпиской `ContentObserver` на `ANIMATOR_DURATION_SCALE` в `rememberReducedMotion()`). Все пространственные пружины, свайпы, `Crossfade` и `LinerShimmerBox` обязаны уважать `rememberReducedMotion()`.
  - Чтение `sheetProgress.value`, `swipeOffsetX.value`, `shimmerAlpha` и `animatedTint` выполняется внутри `graphicsLayer` / `drawBehind` / `derivedStateOf`, а экраны подписываются только на `state.map { it.currentTrack?.id }.distinctUntilChanged()`, чтобы тики `positionMs` (`200 ms`) не вызывали рекомпозицию всего дерева.
  - `TrackListSkeleton` и скелетоны детальных экранов шарят один `rememberShimmerAlphaState()` и плавно переходят в контент через `Crossfade`. Индикаторы `PullToRefreshBox` смещены ниже `headerOverlayHeight`.
- **Haze / Frosted Blur:** Использовать **один общий `LocalAppHazeState`** на уровне `LinerApp` для верхней плашки (Home, Playlist/Album, Artist, Search, Library) и нижней панели навигации. **Никогда не вкладывать `hazeSource` внутрь другого `hazeSource`**. На `PlaylistDetailScreen` и `ArtistScreen` размытая шапка плавно проявляется через `headerBlurAlpha` (`graphicsLayer { alpha = headerBlurAlpha }`) со стабильным контейнером `Box(Modifier.weight(1f))` под sticky-заголовок.
- **Перенос строк:** Названия треков, исполнители и строки текста в плеере должны переноситься (`softWrap = true`), а не обрезаться троеточием (`Ellipsis`), где текст должен читаться полностью.
- **Плеер (`NowPlayingScreen`, `MiniPlayerBar`), лирика и ботом-шиты (`TrackActionSheet`):**
  - Под обложкой в `NowPlayingScreen` зарезервирован стабильный слот `86.dp` (`14.dp` отступ + `72.dp` контейнер) для Spotify-style превью синхронной лирики по левому краю — асинхронная подгрузка/очистка текста при переключении трека никогда не сдвигает обложку по вертикали.
  - Свайпы обложки и `MiniPlayerBar` работают через `Animatable` + `LinerMotion.rubberband` + `VelocityTracker` + `projectMomentum` + `appleMomentumSpring()`. Смена метаданных, обложки (`LinerCoverArt`), иконки Play/Pause/Buffering и состояний загрузки (`DownloadButton`) анимируется через `AnimatedContent`/`Crossfade`, а прогресс-бар `MinimalScrubber` и `MiniPlayerBar` рисуется через `drawBehind` без layout-проходов на тиках.
  - Под кнопками Shuffle / Lyrics / Repeat зарезервировано фиксированное место под индикаторную точку (`alpha`/`scale` в `graphicsLayer`).
  - При клике по действиям в `TrackActionSheet` и модальной очереди вызывается `sheetState.hide()` перед размонтированием (`onDismiss()`), а очередь автоматически скроллится к `currentIndex`.
