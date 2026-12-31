//! The Mac home banner keeps a desktop row and the iPhone's five-sleeve fan.
use super::{
    home,
    icon_button::{IconButton, IconButtonVariant},
    wave_sleeve::tilt,
};
use crate::{app::VasyanApp, icons, motion, theme};
use gpui::{
    Animation, AnimationExt as _, AnyElement, BoxShadow, Context, FontWeight, PathBuilder,
    RenderImage, Task, canvas, div, img, linear_color_stop, linear_gradient, point, prelude::*,
    pulsating_between, px,
};
use std::{f32::consts::PI, sync::Arc, time::Instant};

#[derive(Default)]
pub struct WaveArt {
    sleeves: Vec<Sleeve>,
    pending: Option<Task<()>>,
    generation: u64,
    turn: Option<Instant>,
}

struct Sleeve {
    pos: f32,
    from: f32,
    queue_index: Option<usize>,
    original: Option<Arc<RenderImage>>,
    tilted: Option<Arc<RenderImage>>,
    color: Option<[f32; 3]>,
}

impl Sleeve {
    fn new(app: &VasyanApp, pos: f32, queue_index: Option<usize>, url: Option<&str>) -> Self {
        Self {
            pos,
            from: pos,
            queue_index,
            original: url.and_then(|u| app.cover_for_url(u)),
            tilted: None,
            color: url.and_then(|u| app.cover_ambient.get(u).map(|pair| pair.0)),
        }
    }

    fn key(&self) -> (i8, Option<usize>) {
        (
            (self.pos * 2.) as i8,
            self.original.as_ref().map(|img| img.id.0),
        )
    }
}

impl WaveArt {
    pub fn clear(&mut self, cx: &mut Context<VasyanApp>) {
        self.clear_in(None, cx);
    }

    fn clear_in(&mut self, mut window: Option<&mut gpui::Window>, cx: &mut Context<VasyanApp>) {
        for sleeve in self.sleeves.drain(..) {
            if let Some(image) = sleeve.tilted {
                if let Some(window) = window.as_deref_mut() {
                    cx.drop_image(image, Some(window));
                } else {
                    // Logout can run while GPUI has the active window out of App::windows.
                    cx.defer(move |cx| cx.drop_image(image, None));
                }
            }
        }
        *self = Self::default();
    }
}

// Active playback always uses the five-slot geometry, even at the ends of the queue.
fn slot(index: usize, count: usize) -> f32 {
    let sign = if index % 2 == 0 { 1.0 } else { -1.0 };
    let step = if count % 2 == 0 {
        (index / 2) as f32 + 0.5
    } else {
        index.div_ceil(2) as f32
    };
    step * sign
}

impl VasyanApp {
    pub fn update_wave_art(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if f32::from(self.home_scroll.handle.offset().y) <= -170.0 {
            return;
        }
        self.refresh_wave_sleeves(window, cx);
        if let Some(started) = self.wave_art.turn {
            if !self.reduced_motion && started.elapsed() < motion::DURATION_NORMAL {
                let view = cx.entity_id();
                window.on_next_frame(move |_, cx| cx.notify(view));
            } else {
                self.wave_art.turn = None;
            }
        }
    }

    fn refresh_wave_sleeves(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        // A queue edit (shuffle, play next, repeat) can reveal new artwork
        // without starting another track. Use the existing bounded loader.
        let mut missing = false;
        let mut next: Vec<Sleeve> = if let Some(slots) = self.wave_slots() {
            // Reserve positions even when a track has no image. A slow
            // neighbour must never delay the current track or fill its spot.
            slots
                .iter()
                .enumerate()
                .filter_map(|(i, &index)| {
                    let index = index?;
                    let url = self.wave_track_art(index);
                    missing |= url.is_some_and(|url| !self.cover_cache.contains_key(url));
                    Some(Sleeve::new(self, slot(i, slots.len()), Some(index), url))
                })
                .collect()
        } else {
            let urls = self.wave_cover_urls();
            if urls.iter().any(|url| !self.cover_cache.contains_key(*url)) {
                if self.cover_loading.is_empty() {
                    self.enqueue_missing_covers(cx);
                }
                if self
                    .wave_art
                    .sleeves
                    .first()
                    .is_some_and(|s| s.queue_index.is_some())
                {
                    self.wave_art.clear_in(Some(window), cx);
                }
                return;
            }
            urls.iter()
                .enumerate()
                .map(|(i, &url)| Sleeve::new(self, slot(i, urls.len()), None, Some(url)))
                .collect()
        };
        if missing && self.cover_loading.is_empty() {
            self.enqueue_missing_covers(cx);
        }

        let art = &mut self.wave_art;
        let identity = |s: &Sleeve| (s.queue_index, s.key());
        if next
            .iter()
            .map(identity)
            .eq(art.sleeves.iter().map(identity))
        {
            return;
        }
        let mut jobs = Vec::new();
        for sleeve in &mut next {
            if let Some(old) = art
                .sleeves
                .iter()
                .find(|old| sleeve.queue_index.is_some() && old.queue_index == sleeve.queue_index)
            {
                sleeve.from = if art.generation == self.track_anim_gen {
                    old.from
                } else {
                    old.pos
                };
            }
            // Keep the centre at full resolution. Only the side covers need
            // rasterisation, and late downloads don't invalidate their neighbours.
            if sleeve.pos == 0. {
                continue;
            }
            let Some(source) = &sleeve.original else {
                continue;
            };
            if let Some(old) = art.sleeves.iter_mut().find(|old| old.key() == sleeve.key()) {
                sleeve.tilted = old.tilted.take();
            }
            if sleeve.tilted.is_none() {
                jobs.push((sleeve.key(), source.clone(), sleeve.pos * 9.));
            }
        }
        let turn = if art.generation == self.track_anim_gen {
            art.turn
        } else {
            next.iter().any(|s| s.from != s.pos).then(Instant::now)
        };
        art.clear_in(Some(window), cx);
        art.turn = turn;
        art.sleeves = next;
        art.generation = self.track_anim_gen;
        if jobs.is_empty() {
            return;
        }
        art.pending = Some(cx.spawn(async move |this, cx| {
            let tiles: Vec<_> = cx
                .background_spawn(async move {
                    jobs.into_iter()
                        .filter_map(|(key, image, angle)| {
                            Some((key, Arc::new(tilt(&image, angle)?)))
                        })
                        .collect()
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                for (key, tile) in tiles {
                    if let Some(sleeve) = app.wave_art.sleeves.iter_mut().find(|s| s.key() == key) {
                        sleeve.tilted = Some(tile);
                    }
                }
                cx.notify();
            });
        }));
    }
}

fn contour(app: &VasyanApp) -> AnyElement {
    let cycles = match app.wave_vibe.as_str() {
        "calm" => 1.3,
        "favorite" => 1.8,
        "discover" => 2.6,
        "energy" => 3.3,
        _ => 2.1,
    };
    let accent = app.accent_rgb;
    // Same five paths as the iPhone's empty-library artwork.
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let w = f32::from(bounds.size.width);
            let half = f32::from(bounds.size.height) * 0.5;
            for strand in -2i32..=2 {
                let shift = strand as f32 * 0.48;
                let mut path = PathBuilder::stroke(px(if strand == 0 { 1.6 } else { 1.0 }));
                path.move_to(bounds.origin + point(px(0.), px(half)));
                for step in 1..=96 {
                    let x = step as f32 / 96.;
                    let wave = (x * 2. * PI * cycles + shift).sin();
                    let ripple = (x * 8. * PI + shift * 2.).sin();
                    let y = (x * PI).sin() * (0.68 * wave + 0.24 * ripple);
                    path.line_to(bounds.origin + point(px(w * x), px(half * (1. + 0.84 * y))));
                }
                if let Ok(path) = path.build() {
                    let alpha = (0.8 - strand.abs() as f32 * 0.29) * 0.64;
                    window.paint_path(path, theme::rgb_f32(accent, alpha));
                }
            }
        },
    )
    .size_full()
    .into_any_element()
}

fn artwork(app: &VasyanApp, width: f32, height: f32, cx: &Context<VasyanApp>) -> AnyElement {
    let art = &app.wave_art;
    let count = art.sleeves.len();
    let mut deck = div().relative().flex_none().w(px(width)).h(px(height));
    if count == 0 {
        return deck.child(contour(app)).into_any_element();
    }

    let scale = (height / 0.50).min(width / 1.15);
    let center = width * 0.5;
    let pitch = (width * 0.185).min(scale * 0.223);
    // Warm/cool light on opposite sides, sampled once from the actual covers.
    for sleeve in art.sleeves.iter().take(3) {
        let Some(color) = sleeve.color else { continue };
        let x = center + sleeve.pos * pitch;
        let radius = height * 0.34;
        deck = deck.child(
            div()
                .absolute()
                .rounded_full()
                .left(px(x - radius))
                .top(px(height * 0.5 - radius))
                .size(px(radius * 2.))
                .bg(theme::rgb_f32(color, 0.18))
                .shadow(vec![BoxShadow {
                    color: theme::rgb_f32(color, 0.40),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(radius * 1.5),
                    spread_radius: px(radius * 0.35),
                }]),
        );
    }
    let position = |pos: f32| {
        let depth = pos.abs();
        let side = (scale * (0.405 - depth * 0.046)).round();
        let x = center + pos * (pitch - depth * scale * 0.012);
        let y = height * 0.5 + scale * (depth * 0.034 - 0.016);
        (x, y, side)
    };
    // A single short transition for the whole queue. Cover downloads and
    // hovering never restart it, and stationary artwork requests no frames.
    let progress = art.turn.map_or(1., |start| {
        motion::ease_out_strong(
            start.elapsed().as_secs_f32() / motion::DURATION_NORMAL.as_secs_f32(),
        )
    });
    let mut front = div().absolute().inset_0();
    for sleeve in art.sleeves.iter().rev() {
        let pos = sleeve.pos;
        let slot_id = ((pos + 2.) * 2.) as usize;
        let key = motion::hover_key_indexed("wave-sleeve", slot_id);
        let focus = app.hover_val(key);
        let lift = if app.reduced_motion {
            0.
        } else {
            focus * height * 0.06
        };
        let (x, y, side) = position(pos);
        let (old_x, old_y, old_side) = position(sleeve.from);
        let t = 1. - progress;
        let size = (side + (old_side - side) * t).round();
        let visual_size = if sleeve.tilted.is_some() {
            (size * 1.30).round()
        } else {
            size
        };
        let render = || {
            div()
                .absolute()
                .left(px(x + (old_x - x) * t - visual_size / 2.))
                .top(px(y + (old_y - y) * t - visual_size / 2. - lift))
                .size(px(visual_size))
                .child(if let Some(image) = &sleeve.tilted {
                    img(image.clone()).size_full().into_any_element()
                } else {
                    super::components::render_cover(sleeve.original.clone(), size, size * 0.1125)
                })
        };
        deck = deck.child(render());
        // Keep the hit areas fixed while cards slide, lift or overlap.
        let mut hit = div()
            .id(("wave-sleeve", slot_id))
            .absolute()
            .size(px(side))
            .left(px(x - side / 2.))
            .top(px(y - side / 2.))
            .block_mouse_except_scroll()
            .on_hover(cx.listener(move |this, over, window, cx| {
                this.set_hover(key, *over, window, cx);
            }));
        if let Some(index) = sleeve.queue_index.filter(|_| !app.wave_loading) {
            let generation = app.track_anim_gen;
            hit = hit
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.track_anim_gen != generation
                        || this.wave_loading
                        || !this
                            .wave_slots()
                            .is_some_and(|slots| slots.contains(&Some(index)))
                    {
                        return;
                    }
                    if this.current_index == Some(index) {
                        this.activate_wave(cx);
                    } else {
                        this.play_index(index, cx);
                    }
                }));
        }
        deck = deck.child(hit);
        if pos != 0. && focus > 0. {
            front = front.child(div().absolute().inset_0().opacity(focus).child(render()));
        }
    }
    deck = deck.child(front);
    if app.reduced_motion {
        return deck.into_any_element();
    }
    deck.with_animation(
        "wave-art",
        Animation::new(motion::DURATION_NORMAL).with_easing(motion::ease_out_strong),
        |el, t| el.opacity(t),
    )
    .into_any_element()
}

fn caption(app: &VasyanApp) -> String {
    match app.wave_action() {
        "Повторить" => {
            return app
                .wave_error
                .unwrap_or("Не удалось запустить трек. Повторить?")
                .into();
        }
        "Подбираем…" => return "Подбираем музыку…".into(),
        _ => {}
    }
    if app.is_wave_active
        && let Some(track) = app.current_track()
    {
        let names = track.artist_names();
        return if names.is_empty() {
            track.title.clone()
        } else {
            format!("{} · {names}", track.title)
        };
    }
    let mut artists: Vec<&str> = Vec::new();
    for artist in app
        .liked_tracks
        .iter()
        .take(40)
        .chain(app.history_tracks.iter().take(24))
        .filter_map(|song| song.artists.first())
        .map(|artist| artist.name.trim())
    {
        if artist.is_empty() || artists.contains(&artist) {
            continue;
        }
        if artists.len() == 2 {
            return format!("{} и другие", artists.join(", "));
        }
        artists.push(artist);
    }
    if artists.is_empty() {
        "По твоим любимым трекам".into()
    } else {
        artists.join(", ")
    }
}

fn control(app: &VasyanApp, size: f32, cx: &Context<VasyanApp>) -> AnyElement {
    let action = app.wave_action();
    let icon = match action {
        "Подбираем…" => {
            let dot = div().size(px(10.)).rounded_full().bg(theme::base_bg());
            if app.reduced_motion {
                dot.into_any_element()
            } else {
                dot.with_animation(
                    "wave-pulse",
                    Animation::new(motion::DURATION_BUFFERING)
                        .repeat()
                        .with_easing(pulsating_between(0.35, 1.)),
                    |el, t| el.opacity(t),
                )
                .into_any_element()
            }
        }
        "Повторить" => div()
            .text_size(px(25.))
            .text_color(theme::base_bg())
            .child("↻")
            .into_any_element(),
        _ => {
            let glyph = if action == "Пауза" {
                icons::PAUSE
            } else {
                icons::PLAY
            };
            icons::icon(glyph, size * 0.53, theme::base_bg()).into_any_element()
        }
    };
    let icon = if app.reduced_motion {
        icon
    } else {
        div()
            .flex()
            .items_center()
            .justify_center()
            .child(icon)
            .with_animation(
                ("wave-action", motion::hover_key(action)),
                Animation::new(motion::DURATION_FAST).with_easing(motion::ease_out_strong),
                |el, t| el.opacity(0.45 + 0.55 * t),
            )
            .into_any_element()
    };
    IconButton::new("start-wave-btn", icons::PLAY)
        .size(size)
        .variant(IconButtonVariant::SolidPrimary)
        .render_with_icon(
            app,
            cx,
            cx.listener(|this, _, _, cx| this.activate_wave(cx)),
            icon,
        )
}

pub fn banner(app: &VasyanApp, viewport_w: f32, cx: &Context<VasyanApp>) -> AnyElement {
    // Match the horizontal insets and width cap of the home scroll view.
    let width = (viewport_w - 136.).clamp(210., 1220.);
    let wide = width >= 820.;
    let compact = width < 505.;
    let color = app
        .wave_art
        .sleeves
        .first()
        .and_then(|s| s.color)
        .unwrap_or(app.accent_rgb);
    let background = linear_gradient(
        115.,
        linear_color_stop(
            theme::rgb_f32(theme::blend_rgb(app.backdrop_rgb, color, 0.25), 0.36),
            0.,
        ),
        linear_color_stop(theme::rgb_f32(app.backdrop_rgb, 0.20), 1.),
    );
    let frame = div()
        .relative()
        .flex_none()
        .w_full()
        .min_h(px(144.))
        .rounded_2xl()
        .overflow_hidden()
        .bg(background)
        .flex()
        .justify_center()
        .px(px(if compact { 14. } else { 22. }));
    let title = div()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .text_size(px(if width < 320. { 19. } else { theme::TEXT_HERO }))
                .line_height(px(31.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::text_primary())
                .child("Моя волна"),
        )
        .child(
            div()
                .text_size(px(13.))
                .font_family(theme::FONT_META)
                .text_color(theme::text_secondary())
                .line_height(px(18.))
                .line_clamp(1)
                .child(caption(app)),
        );
    let button = control(app, if wide { 56. } else { 46. }, cx);
    let chips = home::moods(app, cx);
    if wide {
        let w = (width - 662.).clamp(156., 338.);
        frame
            .items_center()
            .gap_5()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(title)
                    .child(chips),
            )
            .child(artwork(app, w, 128., cx))
            .child(button)
            .into_any_element()
    } else {
        let top = div()
            .w_full()
            .flex()
            .items_center()
            .gap_3()
            .child(title.flex_1())
            .when(!compact, |row| {
                row.child(artwork(app, (width * 0.33).min(225.), 74., cx))
            })
            .child(button);
        frame
            .flex_col()
            .py_3()
            .gap_2()
            .when(compact, |col| {
                col.child(div().flex().justify_center().child(artwork(
                    app,
                    (width - 32.).min(245.),
                    94.,
                    cx,
                )))
            })
            .child(top)
            .child(chips)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wave_centers_one_to_five_sleeves() {
        for count in 1..=5 {
            let slots: Vec<_> = (0..count).map(|i| slot(i, count)).collect();
            assert_eq!(slots.iter().sum::<f32>(), 0.);
            assert!(slots.iter().all(|&x| x.abs() <= 2.0));
            assert!(
                slots
                    .windows(2)
                    .all(|s| s[0].abs() <= s[1].abs() && s[0] != s[1])
            );
        }
    }
}
