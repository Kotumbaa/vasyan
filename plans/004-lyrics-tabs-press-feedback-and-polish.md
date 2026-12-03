# 004 — Symmetric lyrics fade, fast tab switch, tactile press feedback, and polish

- **Status**: DONE
- **Commit**: `40024b7`
- **Severity**: MEDIUM / LOW
- **Category**: Purpose & frequency, Physicality, Cohesion, Missed opportunities
- **Estimated scope**: 6 files (`app.rs`, `views/components.rs`, `views/now_playing.rs`, `views/player_bar.rs`, `views/sidebar.rs`, `views/home.rs`)

## Problem

1. `app.rs:1129-1133`: Tab switching dips to `opacity(0.15)` for `210ms`, feeling sluggish for frequent navigation.
2. `views/now_playing.rs:283-296`: Active lyric line fades in over `240ms`, while the previous active line drops from `accent.opacity(0.22)` to `0.0` in a single frame.
3. `views/components.rs`, `views/player_bar.rs`, `views/sidebar.rs`, `views/home.rs`: Most clickable surfaces (`ctrl_btn`, like buttons, track rows, sidebar nav items, mix cards) lack immediate `.active(...)` press feedback on `mouse_down`.
4. Missed opportunities:
   - Play ↔ Pause ↔ Buffering icon swap in `player_bar.rs:210-230` snaps abruptly instead of a `140ms` cross-fade.
   - Network-loaded covers in `components.rs:84-112` pop in abruptly when `cover_cache` fills.
   - Active toggle buttons (`btn-shuffle`, `btn-repeat`, `btn-lyrics`) lack the subtle bottom indicator dot specified in `docs/DESIGN_SYSTEM.md:29`.
   - Mix cards in `views/home.rs:166-176` render a static Play circle without hover emphasis.

## Target

1. **Fast tab switch (`app.rs`):** Use `motion::DURATION_TAB` (`120ms`) and `motion::ease_out_strong` with `opacity(0.72 + 0.28 * delta)` (or `1.0` when `reduced_motion`).
2. **Symmetric lyrics transition (`app.rs` + `views/now_playing.rs`):**
   - Track `prev_active_lyric: Option<usize>` alongside `last_scrolled_lyric: Option<usize>` in `VasyanApp`.
   - Active line fades in (`0.0 -> 0.22` bg alpha, `0.62 -> 1.0` opacity) over `motion::DURATION_LYRICS` (`200ms`).
   - Previous active line simultaneously fades out (`0.22 -> 0.0` bg alpha) over `motion::DURATION_LYRICS` (`200ms`) keyed on `("lyric-prev", lyric_gen)`.
3. **Tactile `.active(...)` press feedback everywhere:**
   - `ctrl_btn` (`player_bar.rs`): `.active(|s| s.bg(theme::hex_alpha(0xFFFFFF, 0.16)).opacity(0.78))`
   - `player-like-btn`, `np-like-btn`, `{row_id}-like`: `.active(|s| s.opacity(0.70))` + subtle pulse animation on like activation (`like_anim_gen`).
   - `nav_item` (`sidebar.rs`): `.active(|s| s.opacity(0.78))`
   - `render_track_row` (`components.rs`) and `mix-card-{idx}` (`home.rs`): `.active(|s| s.opacity(0.84))`.
4. **Polish (Missed Opportunities 1–4):**
   - **Play/Pause/Buffering transition:** Track `play_state_gen: u64` (increment on `is_playing` or `is_buffering` change); wrap icon inside `btn-play-pause` with `motion::DURATION_FAST` (`140ms`) fade (`0.35 + 0.65 * t`).
   - **Cover fade-in:** Record first-loaded generation (`cover_loaded_gen: HashMap<String, u64>`) or animate `img(render_img)` with `("cover-in", url_hash)` over `motion::DURATION_COVER` (`180ms`) `opacity(0.2 + 0.8 * t)` so newly fetched covers glide in smoothly without popping (existing covers already completed their 180ms animation and never replay!).
   - **Active indicator dot:** In `ctrl_btn` (`player_bar.rs`), add a fixed `3px` bottom dot slot (`w(px(4.0)).h(px(4.0)).rounded_full().bg(accent)`) whose opacity is `1.0` when `active` and `0.0` otherwise, preserving exact vertical alignment.
   - **Mix card hover accent (`home.rs`):** Use `.group(SharedString::from(format!("mix-{idx}")))` on the card and `.group_hover(group_name, |s| s.bg(accent.opacity(0.85)))` on the Play circle so hovering a mix card lights up its Play button cleanly.

## Steps

1. Add `prev_active_lyric: Option<usize>`, `play_state_gen: u64`, `like_anim_gen: u64` to `VasyanApp` and update them on state changes.
2. Update `app.rs` tab fade to `motion::DURATION_TAB` (`120ms`, `0.72 -> 1.0`).
3. Update `views/now_playing.rs` to render symmetric fade-in (`active_idx`) and fade-out (`prev_active_lyric`) over `motion::DURATION_LYRICS` (`200ms`).
4. Update `views/components.rs` (`render_cover` 180ms fade-in by stable key, `.active(...)` on track row and like button), `views/sidebar.rs` (`.active(...)`), `views/home.rs` (group hover Play emphasis + `.active(...)`), and `views/player_bar.rs` (Play/Pause `140ms` fade, active indicator dot, `.active(...)`).

## Boundaries

- Do NOT modify `vasyan-core`.
- Keep all animations respecting `app.reduced_motion` (no spatial travel; short gentle opacity only).

## Verification

- **Mechanical**: `cargo build -p vasyan-gpui` and `cargo test --workspace` pass with 0 warnings.
- **Feel check**:
  - Switch between «Главная», «Поиск», «Медиатека» rapidly — crisp, zero dark flash.
  - Play a track with synced LRC lyrics — highlight glides from previous line to next line without sudden snap-off.
  - Click any button/row/card — instant visual feedback on `mouse_down`.
  - Hover over «Миксы дня» cards — Play badge illuminates smoothly.
