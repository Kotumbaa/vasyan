use super::{LibraryTab, Page, VasyanApp};
use crate::win32_window;
use gpui::{
    Context, KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, ScrollDelta,
    ScrollWheelEvent, Window, px, size,
};
use vasyan_core::models::UserPlaylist;

pub(crate) fn slider_ratio_from_x(x_px: f32, left_px: f32, width_px: f32) -> f32 {
    ((x_px - left_px) / width_px.max(1.0)).clamp(0.0, 1.0)
}

pub(crate) fn seek_ms_from_ratio(ratio: f32, duration_ms: u64) -> u64 {
    let target = ((duration_ms as f64) * (ratio.clamp(0.0, 1.0) as f64)).round() as u64;
    target.min(duration_ms)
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
            if dy.abs() < 0.5 || f32::from(p.x).abs() > dy.abs() {
                0.0
            } else {
                (dy / 240.0).clamp(-0.15, 0.15)
            }
        }
    }
}

pub(crate) const GLASS_SLIDER_SPECS: [(&str, &str, f32, f32); 10] = [
    ("Ширина фаски (px)", "bezel_px", 4.0, 44.0),
    ("Преломление (px)", "refract_px", -32.0, 32.0),
    ("RGB-дисперсия", "dispersion", 0.0, 1.2),
    ("Резкость края", "sharp_mix", 0.0, 1.0),
    ("Крутизна спада", "falloff", 0.5, 5.0),
    ("Насыщенность", "vibrancy", 0.8, 2.0),
    ("Снятие тинта в фаске", "tint_fade", 0.0, 1.0),
    ("Яркость блика", "rim_glow", 0.0, 0.6),
    ("Толщина блика (px)", "rim_width_px", 0.5, 6.0),
    ("Шум (анти-бандинг)", "noise", 0.0, 0.06),
];

impl VasyanApp {
    pub fn glass_slider_value(&self, idx: usize) -> f32 {
        let p = self.glass_params;
        match idx {
            0 => p.bezel_px,
            1 => p.refract_px,
            2 => p.dispersion,
            3 => p.sharp_mix,
            4 => p.falloff,
            5 => p.vibrancy,
            6 => p.tint_fade,
            7 => p.rim_glow,
            8 => p.rim_width_px,
            9 => p.noise,
            _ => 0.0,
        }
    }

    pub fn update_glass_slider_from_x(&mut self, idx: usize, x_px: Pixels, cx: &mut Context<Self>) {
        if idx >= GLASS_SLIDER_SPECS.len() {
            return;
        }
        let Some(bounds) = self.glass_slider_bounds[idx].get() else {
            return;
        };
        let ratio = slider_ratio_from_x(
            f32::from(x_px),
            f32::from(bounds.left()),
            f32::from(bounds.size.width),
        );
        let (_, _, min_v, max_v) = GLASS_SLIDER_SPECS[idx];
        let val = min_v + (max_v - min_v) * ratio;
        match idx {
            0 => self.glass_params.bezel_px = val,
            1 => self.glass_params.refract_px = val,
            2 => self.glass_params.dispersion = val,
            3 => self.glass_params.sharp_mix = val,
            4 => self.glass_params.falloff = val,
            5 => self.glass_params.vibrancy = val,
            6 => self.glass_params.tint_fade = val,
            7 => self.glass_params.rim_glow = val,
            8 => self.glass_params.rim_width_px = val,
            9 => self.glass_params.noise = val,
            _ => {}
        }
        gpui::set_liquid_glass_params(self.glass_params);
        cx.notify();
    }

    pub fn reset_liquid_glass_params(&mut self, cx: &mut Context<Self>) {
        self.glass_params = gpui::LiquidGlassParams::default();
        gpui::set_liquid_glass_params(self.glass_params);
        cx.notify();
    }

    pub fn format_liquid_glass_params(&self) -> String {
        let p = self.glass_params;
        format!(
            "bezel_px={:.1}, refract_px={:.1}, dispersion={:.3}, sharp_mix={:.2}, falloff={:.2}, vibrancy={:.2}, tint_fade={:.2}, rim_glow={:.3}, rim_width_px={:.1}, noise={:.4}",
            p.bezel_px, p.refract_px, p.dispersion, p.sharp_mix, p.falloff, p.vibrancy, p.tint_fade, p.rim_glow, p.rim_width_px, p.noise
        )
    }

    pub fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page != page || !self.detail_stack.is_empty() {
            self.page_anim_gen = self.page_anim_gen.wrapping_add(1);
        }
        self.page = page;
        if page == Page::Home { self.refresh_popular(cx); }
        if page == Page::Library {
            self.refresh_library(false, cx);
            if self.library_tab == LibraryTab::History { self.load_history(false, cx); }
        }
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
        if tab != self.library_tab { self.library_scroll.reset(); }
        self.library_tab = tab;
        if tab == LibraryTab::History { self.load_history(false, cx); }
        else { self.refresh_library(false, cx); }
        self.detail_stack.clear();
        self.detail_return_to_now_playing = false;
        self.enqueue_missing_covers(cx);
        cx.notify();
    }

    pub fn open_liked_from_sidebar(&mut self, cx: &mut Context<Self>) {
        self.page = Page::Library;
        self.library_tab = LibraryTab::Liked;
        self.refresh_library(false, cx);
        self.selected_playlist = None;
        self.detail_stack.clear();
        self.detail_return_to_now_playing = false;
        self.now_playing_open = false;
        self.page_anim_gen = self.page_anim_gen.wrapping_add(1);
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
        self.open_playlist(playlist, cx);
    }

    pub fn toggle_now_playing(&mut self, cx: &mut Context<Self>) {
        if self.current_track().is_none() {
            return;
        }
        self.now_playing_open = !self.now_playing_open;
        if self.now_playing_open {
            self.load_lyrics_for_current(cx);
            self.recenter_lyrics();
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


    pub fn toggle_mini_player(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.mini_player_mode {
            if window.is_fullscreen() {
                window.toggle_fullscreen();
            }
            win32_window::restore_if_maximized();
            let current_size = window.viewport_size();
            if f32::from(current_size.width) >= 620.0 && f32::from(current_size.height) >= 300.0 {
                self.saved_window_size = Some(current_size);
            }
            self.mini_player_mode = true;
            self.seek_hover_ratio = None;
            self.seek_bar_bounds.set(None);
            window.resize(size(px(400.0), px(176.0)));
            window.set_floating(true);
            win32_window::set_always_on_top(true);
        } else {
            self.mini_player_mode = false;
            self.seek_hover_ratio = None;
            self.seek_bar_bounds.set(None);
            window.set_floating(false);
            win32_window::set_always_on_top(false);
            let restore = self
                .saved_window_size
                .take()
                .unwrap_or_else(|| size(px(1220.0), px(780.0)));
            window.resize(restore);
        }
        self.wake_ticker();
        cx.notify();
    }

    pub fn toggle_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mini_player_mode {
            self.toggle_mini_player(window, cx);
        }
        window.toggle_fullscreen();
        cx.notify();
    }

    pub fn clear_seek_hover(&mut self, cx: &mut Context<Self>) {
        if self.seek_hover_ratio.take().is_some() {
            cx.notify();
        }
    }

    pub fn update_seek_hover_from_x(
        &mut self,
        x_px: Pixels,
        y_px: Pixels,
        cx: &mut Context<Self>,
    ) {
        if self.duration_ms == 0 || self.current_track().is_none() {
            self.clear_seek_hover(cx);
            return;
        }
        let Some(bounds) = self.seek_bar_bounds.get() else {
            self.clear_seek_hover(cx);
            return;
        };
        let left = f32::from(bounds.left());
        let right = f32::from(bounds.right());
        let top = f32::from(bounds.top()) - 4.0;
        let bottom = f32::from(bounds.bottom()) + 4.0;
        let x = f32::from(x_px);
        let y = f32::from(y_px);
        if x >= left && x <= right && y >= top && y <= bottom {
            let ratio = slider_ratio_from_x(x, left, f32::from(bounds.size.width));
            let changed = self
                .seek_hover_ratio
                .map(|prev| (prev - ratio).abs() > 0.001)
                .unwrap_or(true);
            if changed {
                self.seek_hover_ratio = Some(ratio);
                cx.notify();
            }
        } else {
            self.clear_seek_hover(cx);
        }
    }

    pub fn update_seek_preview_from_x(&mut self, x_px: Pixels, cx: &mut Context<Self>) {
        if let Some(bounds) = self.seek_bar_bounds.get() {
            let ratio = slider_ratio_from_x(
                f32::from(x_px),
                f32::from(bounds.left()),
                f32::from(bounds.size.width),
            );
            self.seek_hover_ratio = Some(ratio);
            self.seek_preview_ms = Some(seek_ms_from_ratio(ratio, self.duration_ms));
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
        if self.dragging_glass_slider.take().is_some() {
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
        if !self.dragging_seek && !self.dragging_vol && self.dragging_glass_slider.is_none() {
            self.update_seek_hover_from_x(ev.position.x, ev.position.y, cx);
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
        if let Some(idx) = self.dragging_glass_slider {
            self.update_glass_slider_from_x(idx, ev.position.x, cx);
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

    pub(super) fn handle_key_down(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        #[cfg(any(windows, target_os = "macos"))]
        if ev.keystroke.key == "escape" && self.updates.spring.target > 0.0 {
            self.dismiss_update(cx);
            return;
        }
        match ev.keystroke.key.as_str() {
            "space" if self.logged_in => {
                self.toggle_play_pause(cx);
            }
            "f11" if self.logged_in => {
                self.toggle_fullscreen(window, cx);
            }
            "escape" if self.logged_in => {
                if self.context_menu.is_some() {
                    self.close_context_menu(cx);
                } else if window.is_fullscreen() {
                    window.toggle_fullscreen();
                    cx.notify();
                } else if self.mini_player_mode {
                    self.toggle_mini_player(window, cx);
                } else if self.now_playing_open {
                    self.close_now_playing(cx);
                }
            }
            _ => {}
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
        assert_eq!(volume_delta_from_wheel(ScrollDelta::Pixels(point(px(20.0), px(2.0)))), 0.0);
        assert!(volume_delta_from_wheel(ScrollDelta::Pixels(point(px(0.0), px(24.0)))) > 0.0);
        assert!(volume_delta_from_wheel(ScrollDelta::Pixels(point(px(0.0), px(-24.0)))) < 0.0);
    }

    #[test]
    fn hover_tooltip_matches_seek_commit_position() {
        let dur_ms = 213_000;
        let left = 120.0;
        let width = 400.0;
        for x in [120.0, 175.5, 320.0, 499.0, 520.0] {
            let ratio = slider_ratio_from_x(x, left, width);
            let hover_ms = seek_ms_from_ratio(ratio, dur_ms);
            let commit_ms = seek_ms_from_ratio(slider_ratio_from_x(x, left, width), dur_ms);
            assert_eq!(hover_ms, commit_ms);
            assert!(hover_ms <= dur_ms);
        }
    }
}
