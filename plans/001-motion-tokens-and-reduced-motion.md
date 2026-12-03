# 001 — Centralize motion tokens, Spring1D, reduced-motion, and event-driven ticker

- **Status**: DONE
- **Commit**: `40024b7`
- **Severity**: MEDIUM (Cohesion/Tokens/Accessibility) + LOW (Idle Ticker)
- **Category**: Cohesion & tokens, Accessibility, Performance
- **Estimated scope**: 4 files (`motion.rs` new, `main.rs`, `app.rs`, `views/settings.rs`)

## Problem

Animation durations (`280ms`, `260ms`, `240ms`, `220ms`, `210ms`, `900ms`) and exponential decay constants (`7.5`, `15.0`, `16.0`) are scattered across `app.rs:251-368`, `views/now_playing.rs:109,286`, and `views/player_bar.rs:72,218`. There is no shared `motion.rs` aligned with `docs/DESIGN_SYSTEM.md` (`LinerMotion`), no `Spring1D` critically damped spring for interruptible transitions, and no `reduced_motion` support. In addition, `app.rs:266-368` wakes the UI loop every `240ms` forever even when paused with zero active animations.

## Target

1. Create `liner-desktop-rs/crates/vasyan-gpui/src/motion.rs` containing:
   - Duration constants matching `docs/DESIGN_SYSTEM.md`:
     - `DURATION_PRESS = Duration::from_millis(110)`
     - `DURATION_FAST = Duration::from_millis(140)`
     - `DURATION_TAB = Duration::from_millis(120)`
     - `DURATION_COVER = Duration::from_millis(180)`
     - `DURATION_LYRICS = Duration::from_millis(200)`
     - `DURATION_NORMAL = Duration::from_millis(220)`
     - `DURATION_SHEET = Duration::from_millis(300)`
     - `DURATION_BUFFERING = Duration::from_millis(900)`
   - Strong UI ease-out curve `pub fn ease_out_strong(t: f32) -> f32` approximating `cubic-bezier(0.23, 1.0, 0.32, 1.0)` (exact Newton-Raphson cubic Bezier solver in ~15 lines, clamped to `[0.0, 1.0]`).
   - Critically damped / configurable 1D spring `pub struct Spring1D`:
     - Fields: `pub value: f32`, `pub velocity: f32`, `pub target: f32`, `damping_ratio: f32`, `response: f32`.
     - Constructors: `Spring1D::critically_damped(initial: f32, response: f32)` (`damping_ratio = 1.0`, e.g. `response = 0.28` for Now Playing, `0.26` for Queue drawer).
     - `pub fn set_target(&mut self, target: f32, reduced_motion: bool)` — when `reduced_motion`, snaps or uses short fade; otherwise updates `target` preserving current `value` and `velocity` (fully interruptible!).
     - `pub fn step(&mut self, dt: f32) -> bool` using semi-implicit Euler (`omega = 2.0 * PI / response`, `stiffness = omega * omega`, `damping = 2.0 * damping_ratio * omega`), snapping to `target` and returning `false` when `(target - value).abs() < 0.001 && velocity.abs() < 0.005`.
     - `pub fn is_active(&self) -> bool`.
   - `pub fn system_reduced_motion() -> bool` (on Windows, safe `extern "system"` FFI call to `user32.dll` `SystemParametersInfoW(0x1042 /* SPI_GETCLIENTAREAANIMATION */, 0, &mut enabled, 0)` returning `!enabled`; on non-Windows returns `false`).
   - Unit tests for `ease_out_strong` monotonicity/endpoints and `Spring1D` convergence + mid-flight interruption without overshoot.
2. Add `reduced_motion: bool` field to `VasyanApp` (initialized from `motion::system_reduced_motion()`) + toggle chip in `views/settings.rs` («Уменьшение движения»: «Включено» / «Выключено»).
3. Event-driven ticker wake in `app.rs`:
   - Add `ticker_wake: Arc<tokio::sync::Notify>` (or `async_channel::Sender<()>` / `Receiver<()>`) in `VasyanApp`.
   - Call `self.wake_ticker()` whenever an animation, scroll wheel, playback state, ambient change, or drawer toggle starts.
   - In `start_ticker`: when `has_active_animations()` → sleep `16ms`; when `is_playing && !is_buffering` → sleep `140ms`; otherwise await `wake_rx.recv()` so idle paused CPU is **0 wakeups/sec**.

## Steps

1. Create `liner-desktop-rs/crates/vasyan-gpui/src/motion.rs` with tokens, `ease_out_strong`, `Spring1D`, `system_reduced_motion()`, and unit tests.
2. Register `mod motion;` in `liner-desktop-rs/crates/vasyan-gpui/src/main.rs`.
3. Add `reduced_motion: bool` and event-driven `ticker_wake` channel (`futures::future::select` or `smol`/GPUI executor + `tokio::sync::Notify` / `async_channel` — note: check `Cargo.toml` dependencies; we can use a `tokio::sync::Notify` awaited via `runtime::run_tokio` OR simple `std::sync::Arc<tokio::sync::Notify>` without adding any new crates!).
4. Add a «Движение и анимации» card in `liner-desktop-rs/crates/vasyan-gpui/src/views/settings.rs` to toggle `reduced_motion`.

## Boundaries

- Do NOT add new external dependencies to `Cargo.toml` (use existing `tokio`, `gpui`, `std`).
- Keep `cargo test --workspace` passing with 0 warnings.

## Verification

- **Mechanical**: `cargo test --workspace` passes (including new `motion::tests`), `cargo build -p vasyan-gpui` exits 0 with 0 warnings.
- **Feel check**: Pause playback and stop interacting — confirm process CPU drops to ~0%. Toggle «Уменьшение движения» in Settings and verify springs snap/crossfade without spatial travel.
