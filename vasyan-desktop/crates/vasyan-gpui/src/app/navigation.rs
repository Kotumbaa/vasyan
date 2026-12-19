use super::{LibraryTab, Page, VasyanApp};
use gpui::{
    Context, KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, ScrollDelta,
    ScrollWheelEvent, Window,
};
use vasyan_core::models::UserPlaylist;

pub(crate) fn slider_ratio_from_x(x_px: f32, left_px: f32, width_px: f32) -> f32 {
    ((x_px - left_px) / width_px.max(1.0)).clamp(0.0, 1.0)
}

pub(crate) fn volume_delta_from_wheel(delta: ScrollDelta) -> f32 {
    match delta {
        ScrollDelta::Lines(l) => {
            if l.y.abs() < 0.01 {
                0.0
            } else {
                l.y.signum() * 0.05 * l.y.abs().clamp(1.0, 3.0)
            }
        }
        ScrollDelta::Pixels(p) => {
            let dy = f32::from(p.y);
            if dy.abs() < 0.5 {
                0.0
            } else {
                (dy / 240.0).clamp(-0.15, 0.15)
            }
        }
    }
}

impl VasyanApp {    pub fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page != page || !self.detail_stack.is_empty() {
            self.page_anim_gen = self.page_anim_gen.wrapping_add(1);
        }
        self.page = page;
        self.detail_stack.clear();
        self.detail_return_to_now_playing = false;
        if self.now_playing_open {
            self.now_playing_open = false;
            self.wake_ticker();
        }
        if page == Page::Settings {
            self.refresh_cache_stats(cx);
        }
        self.enqueue_missing_covers(cx);
        cx.notify();
    }

    pub fn set_library_tab(&mut self, tab: LibraryTab, cx: &mut Context<Self>) {
        self.library_tab = tab;
        self.detail_stack.clear();
        self.detail_return_to_now_playing = false;
        self.library_scroll.reset();
        self.enqueue_missing_covers(cx);
        cx.notify();
    }

    pub fn open_liked_from_sidebar(&mut self, cx: &mut Context<Self>) {
        self.page = Page::Library;
        self.library_tab = LibraryTab::Liked;
        self.selected_playlist = None;
        self.detail_stack.clear();
        self.detail_return_to_now_playing = false;
        self.now_playing_open = false;
        self.page_anim_gen = self.page_anim_gen.wrapping_add(1);
        self.library_scroll.reset();
        self.wake_ticker();
        self.enqueue_missing_covers(cx);
        cx.notify();
    }

    pub fn open_playlist_from_sidebar(&mut self, playlist: UserPlaylist, cx: &mut Context<Self>) {
        self.page = Page::Library;
        self.library_tab = LibraryTab::Playlists;
        self.detail_stack.clear();
        self.detail_return_to_now_playing = false;
        self.now_playing_open = false;
        self.page_anim_gen = self.page_anim_gen.wrapping_add(1);
        self.library_scroll.reset();
        self.open_playlist(playlist, cx);
    }

    pub fn toggle_now_playing(&mut self, cx: &mut Context<Self>) {
        if self.current_track().is_none() {
            return;
        }
        self.now_playing_open = !self.now_playing_open;
        if self.now_playing_open {
            self.load_lyrics_for_current(cx);
        }
        self.wake_ticker();
        cx.notify();
    }

    pub fn close_now_playing(&mut self, cx: &mut Context<Self>) {
        if !self.now_playing_open {
            return;
        }
        self.now_playing_open = false;
        self.wake_ticker();
        cx.notify();
    }

    pub fn toggle_queue(&mut self, cx: &mut Context<Self>) {
        self.queue_open = !self.queue_open;
        self.queue_spring.set_target(
            if self.queue_open { 1.0 } else { 0.0 },
            self.reduced_motion,
        );
        self.wake_ticker();
        cx.notify();
    }

    pub fn set_reduced_motion(&mut self, reduced: bool, cx: &mut Context<Self>) {
        self.reduced_motion = reduced;
        if reduced {
            self.queue_spring
                .set_target(if self.queue_open { 1.0 } else { 0.0 }, true);
            self.accent_rgb = self.target_accent_rgb;
            self.backdrop_rgb = self.target_backdrop_rgb;
        }
        self.wake_ticker();
        cx.notify();
    }


    pub fn update_seek_preview_from_x(&mut self, x_px: Pixels, cx: &mut Context<Self>) {
        if let Some(bounds) = self.seek_bar_bounds.get() {
            let ratio = slider_ratio_from_x(
                f32::from(x_px),
                f32::from(bounds.left()),
                f32::from(bounds.size.width),
            );
            let target = ((self.duration_ms as f64) * (ratio as f64)).round() as u64;
            self.seek_preview_ms = Some(target.min(self.duration_ms));
            cx.notify();
        }
    }

    pub fn update_vol_from_x(&mut self, x_px: Pixels, cx: &mut Context<Self>) {
        if let Some(bounds) = self.vol_bar_bounds.get() {
            let ratio = slider_ratio_from_x(
                f32::from(x_px),
                f32::from(bounds.left()),
                f32::from(bounds.size.width),
            );
            self.set_volume_live(ratio, cx);
        }
    }

    pub fn adjust_volume_wheel(&mut self, ev: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let step = volume_delta_from_wheel(ev.delta);
        if step.abs() < 0.0001 {
            return;
        }
        let next = (self.volume + step).clamp(0.0, 1.0);
        self.set_volume_live(next, cx);
        self.save_settings();
    }

    pub fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        if self.volume > 0.001 {
            self.last_nonzero_volume = self.volume;
            self.set_volume_live(0.0, cx);
        } else {
            let restore = if self.last_nonzero_volume > 0.02 {
                self.last_nonzero_volume
            } else {
                0.5
            };
            self.set_volume_live(restore, cx);
        }
        self.save_settings();
    }

    pub fn finish_active_drags(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        if let Some(key) = self.pressed_key.take() {
            self.press.set(key, false, self.reduced_motion);
            self.wake_ticker();
            changed = true;
        }
        if self.dragging_seek {
            self.dragging_seek = false;
            changed = true;
            if let Some(target_ms) = self.seek_preview_ms.take() {
                self.seek_to(target_ms, cx);
            }
        }
        if self.dragging_vol {
            self.dragging_vol = false;
            self.save_settings();
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    pub(super) fn handle_mouse_move(
        &mut self,
        ev: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.dragging_seek && !self.dragging_vol {
            return;
        }
        if ev.pressed_button != Some(MouseButton::Left) {
            self.finish_active_drags(cx);
            return;
        }
        if self.dragging_seek {
            self.update_seek_preview_from_x(ev.position.x, cx);
        }
        if self.dragging_vol {
            self.update_vol_from_x(ev.position.x, cx);
        }
    }

    pub(super) fn handle_mouse_up(
        &mut self,
        _: &MouseUpEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_active_drags(cx);
    }

    pub(super) fn handle_key_down(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if ev.keystroke.key == "space" && self.logged_in {
            self.toggle_play_pause(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px};

    #[test]
    fn slider_ratio_clamps_beyond_bounds() {
        assert_eq!(slider_ratio_from_x(100.0, 100.0, 200.0), 0.0);
        assert_eq!(slider_ratio_from_x(200.0, 100.0, 200.0), 0.5);
        assert_eq!(slider_ratio_from_x(300.0, 100.0, 200.0), 1.0);
        assert_eq!(slider_ratio_from_x(-50.0, 100.0, 200.0), 0.0);
        assert_eq!(slider_ratio_from_x(999.0, 100.0, 200.0), 1.0);
    }

    #[test]
    fn volume_wheel_delta_steps_cleanly() {
        assert!((volume_delta_from_wheel(ScrollDelta::Lines(point(0.0, 1.0))) - 0.05).abs() < 1e-6);
        assert!((volume_delta_from_wheel(ScrollDelta::Lines(point(0.0, -1.0))) + 0.05).abs() < 1e-6);
        assert!(volume_delta_from_wheel(ScrollDelta::Pixels(point(px(0.0), px(24.0)))) > 0.0);
        assert!(volume_delta_from_wheel(ScrollDelta::Pixels(point(px(0.0), px(-24.0)))) < 0.0);
    }
}
