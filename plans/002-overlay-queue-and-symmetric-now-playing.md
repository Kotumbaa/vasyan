# 002 — Floating overlay Queue Drawer and symmetric spring Now Playing

- **Status**: DONE
- **Commit**: `40024b7`
- **Severity**: HIGH
- **Category**: Performance, Physicality, Interruptibility
- **Estimated scope**: 3 files (`app.rs`, `views/now_playing.rs`, `views/queue_drawer.rs`)

## Problem

1. `app.rs:1107-1117`: `Now Playing` animates `.pt(px((1.0 - delta) * 18.0))` (a layout-mutating padding property) on enter and unmounts instantly on close (`if self.now_playing_open`), breaking spatial symmetry and causing visible jump/disappearance on dismiss.
2. `app.rs:1192-1202`: `Queue Drawer` animates `.w(px(280.0 * queue_progress))` inside the main horizontal flex row, forcing the entire Home view (4-column mix grid + track rows) to recalculate layout and shift width 60 times/sec during open/close.

## Target

1. Replace `queue_progress: f32` with `queue_spring: Spring1D` (`Spring1D::critically_damped(0.0, 0.26)`) and add `now_playing_spring: Spring1D` (`Spring1D::critically_damped(0.0, 0.28)`).
2. Render the main center workspace container (`app.rs`) with `.relative().overflow_hidden()` containing:
   - Base content (`Home` / `Search` / `Library` / `Settings`) occupying `size_full()`, never resized when Queue or Now Playing opens.
   - **Now Playing overlay** (rendered whenever `now_playing_spring.value > 0.005`):
     - `absolute().inset_0().rounded_2xl()` with opaque ambient gradient background (`alpha = 1.0`, blending `BASE_BG_RGB` and `backdrop_rgb`), `p_5()`.
     - Visual entrance/exit driven by `p = now_playing_spring.value.clamp(0.0, 1.0)`:
       - `opacity(p)`
       - When `!reduced_motion`: `top(px((1.0 - p) * 28.0))` on the `absolute()` overlay layer (moves the overlay itself without relayouting its children or the underlying Home grid!).
       - When `reduced_motion`: pure `opacity(p)` with `top(px(0.0))`.
     - Clicking «Назад» or toggling Now Playing sets `now_playing_spring.set_target(0.0, ...)` — symmetric exit path, interruptible mid-flight!
   - **Floating Queue Drawer overlay** (rendered whenever `queue_spring.value > 0.005`):
     - `absolute().top_0().bottom_0().right(px(-288.0 * (1.0 - q)))` (where `q = queue_spring.value.clamp(0.0, 1.0)`), fixed `w(px(280.0))`, `opacity(q)`, subtle elevation shadow (`BoxShadow` blur `24px`, alpha `0.35`), and slightly higher glass opacity (`0.92`) so it reads as a distinct floating glass sheet over the UI (`apple-design §12`).
     - When `reduced_motion`: fixed `right(px(0.0))` with pure `opacity(q)`.
     - Opening/closing Queue NEVER changes the width of the main content area — zero grid jitter!

## Steps

1. In `app.rs`, replace `queue_progress` with `queue_spring: Spring1D` and add `now_playing_spring: Spring1D`. Update `has_active_animations()` and `start_ticker()` to step both springs and wake the ticker on toggle.
2. Update `toggle_now_playing`, `close_now_playing`, `set_page`, `logout`, and `toggle_queue` to drive `now_playing_spring.set_target(...)` / `queue_spring.set_target(...)` and call `self.wake_ticker()`.
3. Refactor the center workspace in `VasyanApp::render` so `main_content`, `now_playing` overlay, and `queue_drawer` overlay stack cleanly inside a `.relative().overflow_hidden()` container without mutating each other's layout dimensions.
4. In `views/queue_drawer.rs`, adjust surface glass opacity to `0.90` and add soft `BoxShadow` so the floating drawer separates cleanly from underlying cards/tracks.

## Boundaries

- Do NOT modify `vasyan-core`.
- Keep all Russian labels and existing keyboard/click behavior intact.

## Verification

- **Mechanical**: `cargo build -p vasyan-gpui` and `cargo test --workspace` pass with 0 warnings.
- **Feel check**:
  - Rapidly spam the Queue button mid-slide — panel reverses smoothly from its current position without restarting or shifting the 4-column Home mix grid.
  - Open and close «Сейчас играет» repeatedly — enters and exits along the exact same vertical path with smooth opacity fade; clicking mid-close smoothly reverses back open.
