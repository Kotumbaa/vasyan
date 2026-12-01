use crate::ui::ambient::CoverAmbient;
use crate::ui::theme;
use crate::{Message, Tab};
use iced::widget::mouse_area;
use iced::{Color, Element};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnimTarget {
    NavTab(Tab),
    LogoutBtn,
    WaveBanner,
    WaveActionBtn,
    WaveVibe(usize),
    QuickTile(usize),
    MixCard(usize),
    TrackRow(u64),
    LikeBtn(u64),
    LikedHero,
    PlaylistCard(usize),
    PlaylistBack,
    PlaylistPlayAll,
    PlayerPlayBtn,
    PlayerControl(u8),
    PlayerLikeBtn,
    PlayerTrackMeta,
    PlayerQueueToggle,
    PlayerNowPlayingToggle,
    PlayerMiniToggle,
    MiniExpand,
    MiniClose,
    NowPlayingBack,
    NowPlayingLike,
    LyricLine(usize),
    DrawerClose,
    DrawerRow(usize),
    SearchSubmit,
    QueueClear,
    SettingsPlatform(usize),
    SettingsClearCache,
}

#[inline]
pub fn track_id_hash(id: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in id.as_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[inline]
pub fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    a + (b - a) * t
}

#[inline]
pub fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color {
        r: (a.r + (b.r - a.r) * t).clamp(0.0, 1.0),
        g: (a.g + (b.g - a.g) * t).clamp(0.0, 1.0),
        b: (a.b + (b.b - a.b) * t).clamp(0.0, 1.0),
        a: (a.a + (b.a - a.a) * t).clamp(0.0, 1.0),
    }
}

pub fn hover_wrap<'a>(el: Element<'a, Message>, target: AnimTarget) -> Element<'a, Message> {
    mouse_area(el)
        .on_enter(Message::HoverChanged(target, true))
        .on_exit(Message::HoverChanged(target, false))
        .into()
}

#[derive(Debug, Clone, Copy)]
struct AnimatedScalar {
    value: f32,
    target: f32,
    speed: f32,
}

impl AnimatedScalar {
    fn new(initial: f32, speed: f32) -> Self {
        Self {
            value: initial,
            target: initial,
            speed,
        }
    }

    fn set_target(&mut self, target: f32, speed: f32) {
        self.target = target;
        self.speed = speed;
    }

    fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
    }

    fn is_active(&self) -> bool {
        (self.target - self.value).abs() > 0.001
    }

    fn step(&mut self, dt: f32) {
        if !self.is_active() {
            self.value = self.target;
            return;
        }
        let alpha = 1.0 - (-self.speed * dt).exp();
        self.value += (self.target - self.value) * alpha;
        if (self.target - self.value).abs() <= 0.001 {
            self.value = self.target;
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct AnimatedColor {
    value: Color,
    target: Color,
    speed: f32,
}

impl AnimatedColor {
    fn new(initial: Color, speed: f32) -> Self {
        Self {
            value: initial,
            target: initial,
            speed,
        }
    }

    fn set_target(&mut self, target: Color) {
        self.target = target;
    }

    fn is_active(&self) -> bool {
        (self.target.r - self.value.r).abs() > 0.002
            || (self.target.g - self.value.g).abs() > 0.002
            || (self.target.b - self.value.b).abs() > 0.002
            || (self.target.a - self.value.a).abs() > 0.002
    }

    fn step(&mut self, dt: f32) {
        if !self.is_active() {
            self.value = self.target;
            return;
        }
        let alpha = 1.0 - (-self.speed * dt).exp();
        self.value = lerp_color(self.value, self.target, alpha);
        if !self.is_active() {
            self.value = self.target;
        }
    }
}

pub struct UiAnimations {
    last_tick: Option<Instant>,
    accent: AnimatedColor,
    backdrop: AnimatedColor,
    art_opacity: AnimatedScalar,
    gradient_shift: AnimatedScalar,
    tab_fade: AnimatedScalar,
    now_playing_open: AnimatedScalar,
    queue_drawer_open: AnimatedScalar,
    track_switch: AnimatedScalar,
    lyrics_scroll_y: AnimatedScalar,
    active_lyric_idx: Option<usize>,
    lyric_highlights: HashMap<usize, AnimatedScalar>,
    is_playing: bool,
    active_hovers: HashSet<AnimTarget>,
    hover_values: HashMap<AnimTarget, AnimatedScalar>,
}

impl UiAnimations {
    pub fn new() -> Self {
        Self {
            last_tick: None,
            accent: AnimatedColor::new(theme::TEXT_PRIMARY, 5.5),
            backdrop: AnimatedColor::new(theme::AMBIENT_BLUE, 4.5),
            art_opacity: AnimatedScalar::new(0.0, 5.0),
            gradient_shift: AnimatedScalar::new(0.0, 6.0),
            tab_fade: AnimatedScalar::new(1.0, 9.0),
            now_playing_open: AnimatedScalar::new(0.0, 10.0),
            queue_drawer_open: AnimatedScalar::new(0.0, 11.0),
            track_switch: AnimatedScalar::new(1.0, 7.5),
            lyrics_scroll_y: AnimatedScalar::new(0.0, 8.0),
            active_lyric_idx: None,
            lyric_highlights: HashMap::new(),
            is_playing: false,
            active_hovers: HashSet::new(),
            hover_values: HashMap::new(),
        }
    }

    pub fn set_hover(&mut self, target: AnimTarget, hovered: bool) {
        if hovered {
            self.active_hovers.insert(target);
            let entry = self
                .hover_values
                .entry(target)
                .or_insert_with(|| AnimatedScalar::new(0.0, 16.0));
            entry.set_target(1.0, 16.0);
        } else {
            self.active_hovers.remove(&target);
            if let Some(entry) = self.hover_values.get_mut(&target) {
                entry.set_target(0.0, 10.0);
            }
        }
        if target == AnimTarget::WaveBanner {
            self.update_gradient_target();
        }
    }

    pub fn hover(&self, target: AnimTarget) -> f32 {
        self.hover_values
            .get(&target)
            .map(|s| s.value.clamp(0.0, 1.0))
            .unwrap_or(0.0)
    }

    pub fn set_ambient(&mut self, ambient: &CoverAmbient) {
        self.accent.set_target(ambient.accent_color);
        self.backdrop.set_target(ambient.backdrop_color);
        let target_art = if ambient.blurred_handle.is_some() {
            0.30
        } else {
            0.0
        };
        self.art_opacity.set_target(target_art, 5.0);
    }

    pub fn set_playing(&mut self, playing: bool) {
        self.is_playing = playing;
        self.update_gradient_target();
    }

    pub fn trigger_tab_transition(&mut self) {
        self.tab_fade.snap(0.0);
        self.tab_fade.set_target(1.0, 9.5);
    }

    pub fn on_tab_changed(&mut self) {
        for target in self.active_hovers.drain() {
            if let Some(entry) = self.hover_values.get_mut(&target) {
                entry.set_target(0.0, 12.0);
            }
        }
        self.trigger_tab_transition();
        self.update_gradient_target();
    }

    fn update_gradient_target(&mut self) {
        let banner_hover = self.active_hovers.contains(&AnimTarget::WaveBanner);
        let target = match (self.is_playing, banner_hover) {
            (true, true) => 1.0,
            (true, false) => 0.55,
            (false, true) => 0.45,
            (false, false) => 0.0,
        };
        self.gradient_shift.set_target(target, 6.0);
    }

    pub fn set_now_playing_open(&mut self, open: bool) {
        self.now_playing_open
            .set_target(if open { 1.0 } else { 0.0 }, if open { 10.0 } else { 12.0 });
    }

    pub fn now_playing_progress(&self) -> f32 {
        self.now_playing_open.value.clamp(0.0, 1.0)
    }

    pub fn set_queue_drawer_open(&mut self, open: bool) {
        self.queue_drawer_open
            .set_target(if open { 1.0 } else { 0.0 }, if open { 11.0 } else { 13.0 });
    }

    pub fn queue_drawer_progress(&self) -> f32 {
        self.queue_drawer_open.value.clamp(0.0, 1.0)
    }

    pub fn trigger_track_switch(&mut self) {
        self.track_switch.snap(0.0);
        self.track_switch.set_target(1.0, 7.5);
    }

    pub fn track_switch_progress(&self) -> f32 {
        self.track_switch.value.clamp(0.0, 1.0)
    }

    pub fn reset_lyrics(&mut self) {
        self.active_lyric_idx = None;
        self.lyric_highlights.clear();
        self.lyrics_scroll_y.snap(0.0);
    }

    pub fn set_active_lyric(&mut self, active: Option<usize>) {
        if self.active_lyric_idx == active {
            return;
        }
        if let Some(prev) = self.active_lyric_idx {
            if let Some(entry) = self.lyric_highlights.get_mut(&prev) {
                entry.set_target(0.0, 7.0);
            }
        }
        self.active_lyric_idx = active;
        if let Some(idx) = active {
            let entry = self
                .lyric_highlights
                .entry(idx)
                .or_insert_with(|| AnimatedScalar::new(0.0, 9.0));
            entry.set_target(1.0, 9.0);
            let target_y = ((idx as f32) * 38.0 - 150.0).max(0.0);
            self.lyrics_scroll_y.set_target(target_y, 7.5);
        }
    }

    pub fn lyric_highlight(&self, idx: usize) -> f32 {
        self.lyric_highlights
            .get(&idx)
            .map(|s| s.value.clamp(0.0, 1.0))
            .unwrap_or(0.0)
    }

    pub fn lyrics_scroll_y(&self) -> f32 {
        self.lyrics_scroll_y.value.max(0.0)
    }

    pub fn is_lyrics_scrolling(&self) -> bool {
        self.lyrics_scroll_y.is_active()
    }

    pub fn is_active(&self) -> bool {
        self.accent.is_active()
            || self.backdrop.is_active()
            || self.art_opacity.is_active()
            || self.gradient_shift.is_active()
            || self.tab_fade.is_active()
            || self.now_playing_open.is_active()
            || self.queue_drawer_open.is_active()
            || self.track_switch.is_active()
            || self.lyrics_scroll_y.is_active()
            || self.lyric_highlights.values().any(AnimatedScalar::is_active)
            || self.hover_values.values().any(AnimatedScalar::is_active)
    }

    pub fn tick(&mut self, now: Instant) {
        let dt = match self.last_tick {
            Some(prev) => now.duration_since(prev).as_secs_f32().clamp(0.001, 0.05),
            None => 1.0 / 60.0,
        };
        self.last_tick = Some(now);

        self.accent.step(dt);
        self.backdrop.step(dt);
        self.art_opacity.step(dt);
        self.gradient_shift.step(dt);
        self.tab_fade.step(dt);
        self.now_playing_open.step(dt);
        self.queue_drawer_open.step(dt);
        self.track_switch.step(dt);
        self.lyrics_scroll_y.step(dt);

        let cur_lyric = self.active_lyric_idx;
        self.lyric_highlights.retain(|&idx, scalar| {
            scalar.step(dt);
            scalar.is_active() || scalar.value > 0.001 || cur_lyric == Some(idx)
        });

        self.hover_values.retain(|target, scalar| {
            scalar.step(dt);
            scalar.is_active() || scalar.value > 0.001 || self.active_hovers.contains(target)
        });

        if !self.is_active() {
            self.last_tick = None;
        }
    }

    pub fn accent(&self) -> Color {
        self.accent.value
    }

    pub fn backdrop(&self) -> Color {
        self.backdrop.value
    }

    pub fn art_opacity(&self) -> f32 {
        self.art_opacity.value.clamp(0.0, 0.35)
    }

    pub fn gradient_shift(&self) -> f32 {
        self.gradient_shift.value.clamp(0.0, 1.0)
    }

    pub fn tab_progress(&self) -> f32 {
        self.tab_fade.value.clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn test_hover_converges_and_prunes() {
        let mut anim = UiAnimations::new();
        assert!(!anim.is_active());

        let target = AnimTarget::NavTab(Tab::Search);
        anim.set_hover(target, true);
        assert!(anim.is_active());

        let mut now = Instant::now();
        for _ in 0..40 {
            now += Duration::from_millis(16);
            anim.tick(now);
        }
        assert!((anim.hover(target) - 1.0).abs() < 0.01);
        assert!(!anim.is_active());

        anim.set_hover(target, false);
        assert!(anim.is_active());
        for _ in 0..60 {
            now += Duration::from_millis(16);
            anim.tick(now);
        }
        assert_eq!(anim.hover(target), 0.0);
        assert!(!anim.is_active());
        assert!(!anim.hover_values.contains_key(&target));
    }

    #[test]
    fn test_ambient_color_transition() {
        let mut anim = UiAnimations::new();
        let target_ambient = CoverAmbient {
            accent_color: Color::from_rgb(0.9, 0.2, 0.4),
            backdrop_color: Color::from_rgb(0.3, 0.1, 0.2),
            blurred_handle: None,
        };
        anim.set_ambient(&target_ambient);
        assert!(anim.is_active());

        let mut now = Instant::now();
        for _ in 0..90 {
            now += Duration::from_millis(16);
            anim.tick(now);
        }
        assert!((anim.accent().r - 0.9).abs() < 0.01);
        assert!((anim.backdrop().r - 0.3).abs() < 0.01);
        assert!(!anim.is_active());
    }
}
