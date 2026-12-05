use super::{LibraryTab, Page, VasyanApp};
use gpui::{Context, KeyDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Window};
use vasyan_core::models::UserPlaylist;

impl VasyanApp {    pub fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page != page || !self.detail_stack.is_empty() {
            self.page_anim_gen = self.page_anim_gen.wrapping_add(1);
        }
        self.page = page;
        self.detail_stack.clear();
        self.detail_return_to_now_playing = false;
        if self.now_playing_open {
            self.now_playing_open = false;
            self.now_playing_spring.set_target(0.0, self.reduced_motion);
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
        self.now_playing_spring.set_target(0.0, self.reduced_motion);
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
        self.now_playing_spring.set_target(0.0, self.reduced_motion);
        self.page_anim_gen = self.page_anim_gen.wrapping_add(1);
        self.library_scroll.reset();
        self.open_playlist(playlist, cx);
    }

    pub fn toggle_now_playing(&mut self, cx: &mut Context<Self>) {
        if self.current_track().is_none() {
            return;
        }
        self.now_playing_open = !self.now_playing_open;
        self.now_playing_spring.set_target(
            if self.now_playing_open { 1.0 } else { 0.0 },
            self.reduced_motion,
        );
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
        self.now_playing_spring.set_target(0.0, self.reduced_motion);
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
            self.now_playing_spring
                .set_target(if self.now_playing_open { 1.0 } else { 0.0 }, true);
            self.accent_rgb = self.target_accent_rgb;
            self.backdrop_rgb = self.target_backdrop_rgb;
        }
        self.wake_ticker();
        cx.notify();
    }


    pub fn update_seek_preview_from_x(&mut self, x_px: Pixels, cx: &mut Context<Self>) {
        if let Some(bounds) = self.seek_bar_bounds.get() {
            let w = f32::from(bounds.size.width).max(1.0);
            let x = f32::from(x_px - bounds.left());
            let ratio = (x / w).clamp(0.0, 1.0);
            let target = ((self.duration_ms as f64) * (ratio as f64)) as u64;
            self.seek_preview_ms = Some(target);
            cx.notify();
        }
    }

    pub fn update_vol_from_x(&mut self, x_px: Pixels, cx: &mut Context<Self>) {
        if let Some(bounds) = self.vol_bar_bounds.get() {
            let w = f32::from(bounds.size.width).max(1.0);
            let x = f32::from(x_px - bounds.left());
            let ratio = (x / w).clamp(0.0, 1.0);
            self.set_volume_live(ratio, cx);
        }
    }

    pub(super) fn handle_mouse_move(
        &mut self,
        ev: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(key) = self.pressed_key.take() {
            self.press.set(key, false, self.reduced_motion);
            self.wake_ticker();
            cx.notify();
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
        if let Some(key) = self.pressed_key.take() {
            self.press.set(key, false, self.reduced_motion);
            self.wake_ticker();
            cx.notify();
        }
        if self.dragging_seek {
            self.dragging_seek = false;
            if let Some(target_ms) = self.seek_preview_ms.take() {
                self.seek_to(target_ms, cx);
            } else {
                cx.notify();
            }
        }
        if self.dragging_vol {
            self.dragging_vol = false;
            self.save_settings();
            cx.notify();
        }
    }

    pub(super) fn handle_key_down(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if ev.keystroke.key == "space" && self.logged_in {
            self.toggle_play_pause(cx);
        }
    }
}
