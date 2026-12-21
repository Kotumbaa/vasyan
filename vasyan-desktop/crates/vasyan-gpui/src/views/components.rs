use crate::app::VasyanApp;
use crate::icons;
use crate::motion;
use crate::smooth_scroll::SmoothScroll;
use crate::theme::{self, FONT_FAMILY, FONT_META};
use crate::views::button::GlassButton;
use crate::views::icon_button::IconButton;
use gpui::{
    Animation, AnimationExt as _, AnyElement, ClickEvent, Context, ElementId, Hsla, MouseButton,
    ObjectFit, RenderImage, SharedString, UniformList, Window, div, img, prelude::*, px,
    uniform_list,
};
use std::ops::Range;
use std::sync::Arc;
use vasyan_core::models::Track;

#[derive(Clone, Copy)]
pub enum TrackClickAction {
    PlayPopular(usize),
    PlayLiked(usize),
    PlayPlaylist(usize),
    PlaySearch(usize),
    PlayMix(usize, usize),
    PlayDetail(usize),
}

/// Builder for a rounded album/track cover with optional fade-in animation.
pub struct CoverImage {
    cover: Option<Arc<RenderImage>>,
    size_px: f32,
    rounding_px: f32,
    fade_key: Option<u64>,
}

impl CoverImage {
    pub fn new(cover: Option<Arc<RenderImage>>) -> Self {
        Self {
            cover,
            size_px: 46.0,
            rounding_px: 8.0,
            fade_key: None,
        }
    }

    pub fn size(mut self, size_px: f32) -> Self {
        self.size_px = size_px;
        self
    }

    pub fn rounding(mut self, rounding_px: f32) -> Self {
        self.rounding_px = rounding_px;
        self
    }

    pub fn fade(mut self, fade_key: Option<u64>) -> Self {
        self.fade_key = fade_key;
        self
    }

    pub fn render(self) -> AnyElement {
        match self.cover {
            Some(render_img) => {
                let base = img(render_img)
                    .w(px(self.size_px))
                    .h(px(self.size_px))
                    .object_fit(ObjectFit::Cover)
                    .rounded(px(self.rounding_px))
                    .flex_none();
                if let Some(key) = self.fade_key {
                    base.with_animation(
                        ("cover-in", key),
                        Animation::new(motion::DURATION_COVER).with_easing(motion::ease_out_strong),
                        |el, t| el.opacity(0.20 + 0.80 * t),
                    )
                    .into_any_element()
                } else {
                    base.into_any_element()
                }
            }
            None => div()
                .w(px(self.size_px))
                .h(px(self.size_px))
                .rounded(px(self.rounding_px))
                .bg(theme::surface_elevated(0.75))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(icons::icon(
                    icons::MUSIC_NOTE,
                    (self.size_px * 0.36).clamp(16.0, 44.0),
                    theme::text_muted(),
                ))
                .into_any_element(),
        }
    }
}

pub fn render_cover(
    cover: Option<Arc<RenderImage>>,
    size_px: f32,
    rounding_px: f32,
) -> AnyElement {
    CoverImage::new(cover).size(size_px).rounding(rounding_px).render()
}

pub fn render_cover_animated(
    cover: Option<Arc<RenderImage>>,
    size_px: f32,
    rounding_px: f32,
    fade_key: Option<u64>,
) -> AnyElement {
    CoverImage::new(cover)
        .size(size_px)
        .rounding(rounding_px)
        .fade(fade_key)
        .render()
}

/// Shared detail/subpage header with a "Назад" glass button and a title.
pub struct BackHeader {
    button_id: SharedString,
    title: SharedString,
    prominent: bool,
}

impl BackHeader {
    pub fn new(button_id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            button_id: button_id.into(),
            title: title.into(),
            prominent: false,
        }
    }

    pub fn prominent(mut self, prominent: bool) -> Self {
        self.prominent = prominent;
        self
    }

    pub fn render(
        self,
        app: &VasyanApp,
        cx: &Context<VasyanApp>,
        on_back: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> AnyElement {
        let title_el = if self.prominent {
            div()
                .text_base()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme::text_primary())
        } else {
            div()
                .text_sm()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme::text_secondary())
        };
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                GlassButton::new(self.button_id, "Назад")
                    .icon(icons::CHEVRON_LEFT)
                    .render(app, cx, on_back),
            )
            .child(title_el.child(self.title))
            .into_any_element()
    }
}

pub fn render_track_row(
    app: &VasyanApp,
    track: &Track,
    row_id: String,
    action: TrackClickAction,
    accent: Hsla,
    cx: &Context<VasyanApp>,
) -> AnyElement {
    let is_active = app
        .current_track()
        .map(|t| t.id == track.id)
        .unwrap_or(false);
    let is_liked = app.liked_ids.contains(&track.id);
    let cover = app.cover_for_track(track);
    let cover_fade_key = app.cover_fade_key(track, &row_id);
    let track_id_for_like = track.id.clone();
    let just_liked = !app.reduced_motion
        && is_liked
        && app.last_liked_track_id.as_deref() == Some(track.id.as_str());
    let like_gen = app.like_anim_gen;

    let row_hk = motion::hover_key(&row_id);
    let row_h = app.hover_val(row_hk);
    let track_for_menu = track.clone();
    let track_for_hover = track.clone();
    let track_for_press = track.clone();
    let playlist_row_idx = match action {
        TrackClickAction::PlayPlaylist(idx) => Some(idx),
        _ => None,
    };
    let like_id = format!("{row_id}-like");
    let like_hk = motion::hover_key(&like_id);
    let like_h = app.hover_val(like_hk);
    let artist_link_id = format!("{row_id}-artist");
    let artist_hk = motion::hover_key(&artist_link_id);
    let artist_h = app.hover_val(artist_hk);
    let album_link_id = format!("{row_id}-album");
    let album_hk = motion::hover_key(&album_link_id);
    let album_h = app.hover_val(album_hk);

    let primary_artist = track.artists.first().cloned();
    let artist_display = track.artist_names();
    let artist_clickable = primary_artist
        .as_ref()
        .map(|a| !a.name.trim().is_empty())
        .unwrap_or(false);
    let album_info = track
        .album
        .as_ref()
        .filter(|a| !a.id.is_empty() && a.id != "unknown" && !a.title.trim().is_empty())
        .cloned();
    let album_cover_hint = track.cover.as_ref().and_then(|c| c.url.clone());

    let row_bg = if is_active {
        accent.opacity(0.18 + 0.08 * row_h)
    } else {
        theme::hex_alpha(0xFFFFFF, 0.075 * row_h)
    };

    let title_color = if is_active {
        accent
    } else {
        theme::text_primary()
    };

    let dur_text = if track.duration_ms > 0 {
        theme::format_duration(track.duration_ms)
    } else {
        String::new()
    };

    div()
        .id(SharedString::from(row_id.clone()))
        .w_full()
        .min_w_0()
        .min_h(px(62.0))
        .px_3()
        .py_2()
        .rounded_xl()
        .bg(row_bg)
        .active(|s| s.opacity(0.84))
        .cursor_pointer()
        .flex()
        .items_center()
        .gap_3()
        .font_family(FONT_FAMILY)
        .on_hover(cx.listener(move |this, hovered, window, cx| {
            this.set_hover(row_hk, *hovered, window, cx);
            if *hovered {
                crate::playback::schedule_hover_pre_resolve(
                    this.api.clone(),
                    track_for_hover.clone(),
                    this.preferred_platform.clone(),
                );
            } else {
                crate::playback::cancel_hover_pre_resolve(&track_for_hover.id);
            }
        }))
        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, _| {
            crate::playback::pre_resolve_track(
                this.api.clone(),
                track_for_press.clone(),
                this.preferred_platform.clone(),
            );
        }))
        .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
            cx.stop_propagation();
            let (pl_id, item_id) = match playlist_row_idx {
                Some(idx) => (
                    this.selected_playlist.as_ref().map(|p| p.id.clone()),
                    this.playlist_item_ids.get(idx).cloned(),
                ),
                None => (None, None),
            };
            this.open_track_context_menu(
                track_for_menu.clone(),
                ev.position,
                pl_id,
                item_id,
                cx,
            );
        }))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.handle_track_click(action, cx);
        }))
        .child(render_cover_animated(cover, 46.0, 10.0, cover_fade_key))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_size(px(theme::TEXT_BODY))
                        .line_height(gpui::relative(theme::LEADING_TIGHT))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(title_color)
                        .line_clamp(1)
                        .child(track.title.clone()),
                )
                .child({
                    let has_album = album_info.is_some();
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .overflow_hidden()
                        .font_family(FONT_META)
                        .child(if artist_clickable {
                            let a = primary_artist.unwrap();
                            let a_id = a.id;
                            let a_name = a.name;
                            let base = div()
                                .id(SharedString::from(artist_link_id))
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .text_xs()
                                .text_color(if artist_h > 0.35 {
                                    theme::text_primary()
                                } else {
                                    theme::text_secondary()
                                })
                                .on_hover(cx.listener(move |this, hovered, window, cx| {
                                    this.set_hover(artist_hk, *hovered, window, cx);
                                }))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.open_artist_for_ref(a_id.clone(), a_name.clone(), cx);
                                }))
                                .child(artist_display);
                            if has_album {
                                base.flex_none().max_w(px(220.0)).into_any_element()
                            } else {
                                base.into_any_element()
                            }
                        } else {
                            let base = div()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_xs()
                                .text_color(theme::text_secondary())
                                .child(artist_display);
                            if has_album {
                                base.flex_none().max_w(px(220.0)).into_any_element()
                            } else {
                                base.into_any_element()
                            }
                        })
                        .when_some(album_info, |row, alb| {
                            let alb_id = alb.id;
                            let alb_title = alb.title.clone();
                            let cover_hint = album_cover_hint.clone();
                            row.child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(theme::text_muted())
                                    .child("·"),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(album_link_id))
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .cursor_pointer()
                                    .text_xs()
                                    .text_color(if album_h > 0.35 {
                                        theme::text_primary()
                                    } else {
                                        theme::text_muted()
                                    })
                                    .on_hover(cx.listener(move |this, hovered, window, cx| {
                                        this.set_hover(album_hk, *hovered, window, cx);
                                    }))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.open_album_by_id(
                                            alb_id.clone(),
                                            alb_title.clone(),
                                            cover_hint.clone(),
                                            cx,
                                        );
                                    }))
                                    .child(alb.title),
                            )
                        })
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2p5()
                .flex_none()
                .child(
                    IconButton::new(
                        like_id,
                        if is_liked {
                            icons::HEART_FILL
                        } else {
                            icons::HEART_LINE
                        },
                    )
                    .size(30.0)
                    .icon_size(15.0)
                    .stop_propagation()
                    .icon_color(if is_liked {
                        accent
                    } else if like_h > 0.3 {
                        theme::text_primary()
                    } else {
                        theme::text_muted()
                    })
                    .pop_anim(if just_liked { Some(like_gen) } else { None })
                    .render(
                        app,
                        cx,
                        cx.listener(move |this, _, _, cx| {
                            this.toggle_like(track_id_for_like.clone(), cx);
                        }),
                    ),
                )
                .when(!dur_text.is_empty(), |el| {
                    el.child(
                        div()
                            .w(px(40.0))
                            .text_right()
                            .text_xs()
                            .font_family(FONT_META)
                            .text_color(theme::text_muted())
                            .child(dur_text),
                    )
                }),
        )
        .into_any_element()
}

pub fn loading_tracks(rows: usize, title: Option<&str>) -> AnyElement {
    let placeholder = |w: f32, h: f32| {
        div().w(px(w)).h(px(h)).rounded_md().bg(theme::hex_alpha(0xFFFFFF, 0.065))
    };
    div().w_full().flex_none().flex().flex_col().overflow_hidden()
        .when_some(title, |el, text| el.child(
            div().p_5().flex().items_center().gap_5()
                .child(placeholder(176.0, 176.0))
                .child(div().flex().flex_col().gap_3()
                    .child(if text.is_empty() {
                        placeholder(216.0, 24.0)
                    } else {
                        div().text_size(px(theme::TEXT_TITLE)).text_color(theme::text_primary())
                            .line_clamp(1).child(text.to_owned())
                    }).child(placeholder(132.0, 14.0))),
        ))
        .children((0..rows).map(|i| {
            div().h(px(crate::smooth_scroll::TRACK_PITCH)).flex_none().px_3()
                .flex().items_center().gap_3().child(placeholder(44.0, 44.0))
                .child(div().flex().flex_col().gap_2()
                    .child(placeholder([174.0, 132.0, 202.0][i % 3], 12.0))
                    .child(placeholder(102.0, 9.0)))
        }))
        .into_any_element()
}

fn visible_rows(total: usize, first: usize, height: f32) -> Range<usize> {
    let count = (height.max(660.0) / crate::smooth_scroll::TRACK_PITCH).ceil() as usize;
    first.saturating_sub(6).min(total)..(first + count + 6).min(total)
}

// The outer surface scrolls the variable-height header and the list together.
// Bound the uniform list to a moving window, otherwise GPUI lays out its full
// content height inside the parent. Spacers keep the outer scroll range stable.
pub fn virtual_track_grid(
    item_count: usize,
    get_tracks: fn(&VasyanApp) -> &[Track],
    scroll: &SmoothScroll,
    columns: usize,
    prefix: &'static str,
    action: fn(usize) -> TrackClickAction,
    cx: &Context<VasyanApp>,
) -> AnyElement {
    use crate::smooth_scroll::TRACK_PITCH;
    let total = item_count.div_ceil(columns);
    let rows = visible_rows(total, scroll.first_track_row(), scroll.handle.bounds().size.height.into());
    let header = scroll.track_list_top.clone();
    let handle = scroll.handle.clone();
    let entity = cx.entity().downgrade();
    let first_row = rows.start;
    let list = uniform_list(
        prefix,
        rows.len(),
        cx.processor(move |app, range: Range<usize>, _window, cx| {
            let tracks = get_tracks(app);
            let accent = theme::rgb_f32(app.accent_rgb, 1.0);
            range.map(|row| {
                let start = (first_row + row) * columns;
                div().w_full().h(px(TRACK_PITCH)).pb(px(4.0)).flex_none().flex().gap_4()
                    .children((start..start + columns).map(|idx| {
                        div().flex_1().min_w_0().when_some(tracks.get(idx), |el, track| {
                            el.child(render_track_row(app, track, format!("{prefix}-{idx}"), action(idx), accent, cx))
                        })
                    }))
            }).collect::<Vec<_>>()
        }),
    ).flex_none().w_full().h(px(rows.len() as f32 * TRACK_PITCH));
    div().w_full().flex_none().flex().flex_col()
        .on_children_prepainted(move |bounds, _, cx| {
            if let Some(first) = bounds.first() {
                let top = f32::from(first.top() - handle.bounds().top() - handle.offset().y);
                if (header.replace(top) - top).abs() > 0.5 {
                    let _ = entity.update(cx, |_, cx| cx.notify());
                }
            }
        })
        .child(div().flex_none().h(px(rows.start as f32 * TRACK_PITCH)))
        .when(!rows.is_empty(), |el| el.child(list))
        .child(div().flex_none().h(px((total - rows.end) as f32 * TRACK_PITCH)))
        .into_any_element()
}

#[test]
fn large_list_builds_only_visible_rows_and_overscan() {
    assert_eq!(visible_rows(100_000, 50_000, 792.0), 49_994..50_018);
    assert_eq!(visible_rows(4, 0, 792.0), 0..4);
}

pub fn virtual_track_list<S, T, A>(
    id: impl Into<ElementId>,
    item_count: usize,
    scroll: &SmoothScroll,
    get_scroll: S,
    get_tracks: T,
    row_prefix: &'static str,
    make_action: A,
    cx: &Context<VasyanApp>,
) -> UniformList
where
    S: Fn(&mut VasyanApp) -> &mut SmoothScroll + Copy + 'static,
    T: Fn(&VasyanApp) -> &[Track] + Copy + 'static,
    A: Fn(usize) -> TrackClickAction + Copy + 'static,
{
    uniform_list(
        id,
        item_count,
        cx.processor(move |this, range: Range<usize>, _window, cx| {
            let accent = theme::rgb_f32(this.accent_rgb, 1.0);
            let tracks = get_tracks(this);
            range
                .filter_map(|idx| {
                    tracks.get(idx).map(|track| {
                        div().w_full().pb(px(4.0)).child(render_track_row(
                            this,
                            track,
                            format!("{row_prefix}-{idx}"),
                            make_action(idx),
                            accent,
                            cx,
                        ))
                    })
                })
                .collect::<Vec<_>>()
        }),
    )
    .track_scroll(scroll.uniform.clone())
    .on_scroll_wheel(cx.listener(move |this, ev, _, cx| {
        cx.stop_propagation();
        let reduced = this.reduced_motion;
        get_scroll(this).on_wheel(ev, reduced);
        cx.notify();
    }))
    .size_full()
    .pr_2()
    .pb(px(112.0))
}
