# 003 — 1:1 drag Seek/Volume sliders and touchpad-aware SmoothScroll with lyrics cooldown

- **Status**: DONE
- **Commit**: `40024b7`
- **Severity**: HIGH
- **Category**: Interruptibility, Direct Manipulation, Physicality
- **Estimated scope**: 3 files (`smooth_scroll.rs`, `app.rs`, `views/player_bar.rs`)

## Problem

1. `views/player_bar.rs:279-291` and `374-383`: Seek and volume bars only handle `on_mouse_down`. Users cannot drag 1:1 continuously, seek triggers audio decoding immediately before mouse release, and there is no thumb indicator on hover/drag.
2. `smooth_scroll.rs:20-36`: `ScrollDelta::Pixels(p)` (Windows Precision Touchpad / macOS trackpad, which already provides native OS 1:1 momentum) is damped through `1 - exp(-dt * 15)`, adding noticeable lag. Also, in `app.rs:344-350`, automatic lyrics scrolling overrides manual user scrolling on the next tick.

## Target

1. **Direct 1:1 Seek & Volume dragging (`app.rs` + `views/player_bar.rs`):**
   - Add fields to `VasyanApp`:
     - `pub dragging_seek: bool`
     - `pub seek_preview_ms: Option<u64>`
     - `pub dragging_vol: bool`
   - On `seek-bar` `on_mouse_down`: set `dragging_seek = true`, compute `ratio` from `seek_bar_bounds`, set `seek_preview_ms = Some(target_ms)` (immediate 1:1 visual update, do NOT restart audio decoder yet!).
   - On `volume-bar` `on_mouse_down`: set `dragging_vol = true`, update `set_volume(ratio)` immediately (audio volume updates live 1:1 without decode latency).
   - On `vasyan-root` (`app.rs`): add `.on_mouse_move(...)` and `.on_mouse_up(MouseButton::Left, ...)`:
     - While `dragging_seek`: update `seek_preview_ms` 1:1 with pointer X even if cursor leaves the bar vertically! On `mouse_up`: commit `seek_to(preview_ms)`, clear `dragging_seek = false` and `seek_preview_ms = None`.
     - While `dragging_vol`: update `set_volume(ratio)` 1:1 with pointer X. On `mouse_up`: `dragging_vol = false`, save settings.
   - Visual feedback in `player_bar.rs`:
     - Display `seek_preview_ms.unwrap_or(app.position_ms)` for both progress bar width and left timestamp.
     - Show a crisp circular white thumb (`12px`, centered on the current progress/volume position, clamped inside bar) when dragging or hovering the bar (`group("seek-bar")` / `group_hover`), and slightly thicken the track (`4px -> 6px`) while dragging/hovering.
2. **Touchpad-aware `SmoothScroll` + lyrics manual-scroll cooldown (`smooth_scroll.rs` + `app.rs`):**
   - In `SmoothScroll::on_wheel(&mut self, event: &ScrollWheelEvent, reduced_motion: bool)`:
     - Keep `last_user_scroll: Option<Instant>`.
     - For `ScrollDelta::Pixels(p)` (or `reduced_motion == true`): apply delta immediately 1:1 (`current_y = (cur + delta_y).clamp(-max_y, 0.0)`, `target_y = current_y`, `animating = false`, `handle.set_offset(...)`).
     - For `ScrollDelta::Lines(l)` (mouse wheel): accumulate into `target_y` with smooth exponential damping (`factor = 1.0 - (-dt * 14.0).exp()`).
   - Add `pub fn user_scrolled_recently(&self, cooldown: Duration) -> bool`.
   - In `app.rs` ticker: only call `app.lyrics_scroll.scroll_to_center_item(ix)` when `!app.lyrics_scroll.user_scrolled_recently(Duration::from_millis(3500))`.

## Steps

1. Update `smooth_scroll.rs` with `ScrollDelta::Pixels` 1:1 passthrough, `reduced_motion` support, and `last_user_scroll` / `user_scrolled_recently(cooldown)`.
2. Update all `.on_wheel(ev)` call sites to pass `this.reduced_motion` and call `this.wake_ticker()`.
3. Add `dragging_seek`, `seek_preview_ms`, `dragging_vol` to `VasyanApp` and wire `on_mouse_move` + `on_mouse_up` on `vasyan-root`.
4. Update `views/player_bar.rs` to show `seek_preview_ms`, hover/drag thumb indicator, and thickened track on hover/drag.

## Boundaries

- Do NOT modify `vasyan-core`.
- Ensure `save_settings()` is called once on `mouse_up` for volume drag, not on every `mouse_move` frame (avoid disk thrashing!).

## Verification

- **Mechanical**: `cargo build -p vasyan-gpui` and `cargo test --workspace` pass with 0 warnings.
- **Feel check**:
  - Drag the seek bar left and right smoothly — timestamp and thumb follow cursor 1:1 even when moving cursor slightly above/below the bar; audio jumps cleanly once on mouse release.
  - Drag volume bar smoothly — volume changes continuously with zero stutter.
  - In «Сейчас играет», scroll lyrics manually with mouse wheel — auto-scroll yields for ~3.5s instead of fighting the user.
