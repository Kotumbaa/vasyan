use crate::app::VasyanApp;
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use crate::win32_window;
use gpui::{
    Animation, AnimationExt as _, AnyElement, BoxShadow, Context, Hsla, MouseButton, ObjectFit,
    RenderImage, SharedString, Window, div, img, linear_color_stop, linear_gradient, point,
    prelude::*, px,
};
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

pub fn titlebar_controls(
    app: &VasyanApp,
    window: &Window,
    cx: &Context<VasyanApp>,
) -> AnyElement {
    let is_max = window.is_maximized();
    div()
        .flex()
        .items_center()
        .gap_1()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(window_btn(
            app,
            "win-min",
            icons::WIN_MIN,
            false,
            cx,
            |_, window, _| {
                window.minimize_window();
            },
        ))
        .child(window_btn(
            app,
            "win-max",
            if is_max {
                icons::WIN_RESTORE
            } else {
                icons::WIN_MAX
            },
            false,
            cx,
            |_, _, _| {
                win32_window::toggle_maximize();
            },
        ))
        .child(window_btn(
            app,
            "win-close",
            icons::WIN_CLOSE,
            true,
            cx,
            |_, window, _| {
                window.remove_window();
            },
        ))
        .into_any_element()
}

fn window_btn(
    app: &VasyanApp,
    id: &'static str,
    icon_path: &'static str,
    is_close: bool,
    cx: &Context<VasyanApp>,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let hk = motion::hover_key(id);
    let h = app.hover_val(hk);
    let bg = if is_close {
        theme::hex_alpha(0xD94848, 0.85 * h)
    } else {
        theme::hex_alpha(0xFFFFFF, 0.12 * h)
    };
    let icon_color = if h > 0.35 {
        theme::text_primary()
    } else {
        theme::text_secondary()
    };
    div()
        .id(id)
        .w(px(36.0))
        .h(px(28.0))
        .rounded_lg()
        .bg(bg)
        .active(|s| s.opacity(0.72))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .on_hover(cx.listener(move |this, hovered, window, cx| {
            this.set_hover(hk, *hovered, window, cx);
        }))
        .on_click(on_click)
        .child(icons::icon(icon_path, 14.0, icon_color))
}

pub fn render_cover(
    cover: Option<Arc<RenderImage>>,
    size_px: f32,
    rounding_px: f32,
) -> AnyElement {
    render_cover_animated(cover, size_px, rounding_px, None)
}

pub fn render_cover_animated(
    cover: Option<Arc<RenderImage>>,
    size_px: f32,
    rounding_px: f32,
    fade_key: Option<u64>,
) -> AnyElement {
    match cover {
        Some(render_img) => {
            let base = img(render_img)
                .w(px(size_px))
                .h(px(size_px))
                .object_fit(ObjectFit::Cover)
                .rounded(px(rounding_px))
                .flex_none();
            if let Some(key) = fade_key {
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
            .w(px(size_px))
            .h(px(size_px))
            .rounded(px(rounding_px))
            .bg(theme::surface_elevated(0.75))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .child(icons::icon(
                icons::MUSIC_NOTE,
                (size_px * 0.36).clamp(16.0, 44.0),
                theme::text_muted(),
            ))
            .into_any_element(),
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
                        .text_sm()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(title_color)
                        .line_clamp(1)
                        .child(track.title.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .min_w_0()
                        .overflow_hidden()
                        .child(if artist_clickable {
                            let a = primary_artist.unwrap();
                            let a_id = a.id;
                            let a_name = a.name;
                            div()
                                .id(SharedString::from(artist_link_id))
                                .min_w_0()
                                .cursor_pointer()
                                .text_xs()
                                .text_color(if artist_h > 0.35 {
                                    theme::text_primary()
                                } else {
                                    theme::text_secondary()
                                })
                                .line_clamp(1)
                                .on_hover(cx.listener(move |this, hovered, window, cx| {
                                    this.set_hover(artist_hk, *hovered, window, cx);
                                }))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.open_artist_for_ref(a_id.clone(), a_name.clone(), cx);
                                }))
                                .child(artist_display)
                                .into_any_element()
                        } else {
                            div()
                                .min_w_0()
                                .text_xs()
                                .text_color(theme::text_secondary())
                                .line_clamp(1)
                                .child(artist_display)
                                .into_any_element()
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
                                    .cursor_pointer()
                                    .text_xs()
                                    .text_color(if album_h > 0.35 {
                                        theme::text_primary()
                                    } else {
                                        theme::text_muted()
                                    })
                                    .line_clamp(1)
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
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2p5()
                .flex_none()
                .child(
                    div()
                        .id(SharedString::from(like_id))
                        .w(px(30.0))
                        .h(px(30.0))
                        .rounded_full()
                        .bg(theme::hex_alpha(0xFFFFFF, 0.11 * like_h))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .active(|s| s.opacity(0.70))
                        .on_hover(cx.listener(move |this, hovered, window, cx| {
                            this.set_hover(like_hk, *hovered, window, cx);
                        }))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_like(track_id_for_like.clone(), cx);
                        }))
                        .child({
                            let heart = icons::icon(
                                if is_liked {
                                    icons::HEART_FILL
                                } else {
                                    icons::HEART_LINE
                                },
                                15.0,
                                if is_liked {
                                    accent
                                } else if like_h > 0.3 {
                                    theme::text_primary()
                                } else {
                                    theme::text_muted()
                                },
                            );
                            if just_liked {
                                div()
                                    .child(heart)
                                    .with_animation(
                                        ("row-like-pop", like_gen),
                                        Animation::new(motion::DURATION_FAST)
                                            .with_easing(motion::ease_out_strong),
                                        |el, t| el.opacity(0.45 + 0.55 * t),
                                    )
                                    .into_any_element()
                            } else {
                                heart.into_any_element()
                            }
                        }),
                )
                .when(!dur_text.is_empty(), |el| {
                    el.child(
                        div()
                            .w(px(40.0))
                            .text_right()
                            .text_xs()
                            .text_color(theme::text_muted())
                            .child(dur_text),
                    )
                }),
        )
        .into_any_element()
}

/// Configuration for [`render_glass_pill`].
pub struct GlassPill<'a> {
    pub id: SharedString,
    pub label: SharedString,
    pub icon: Option<&'static str>,
    pub active: bool,
    pub hover_key: u64,
    pub height: f32,
    pub px_pad: f32,
    pub text_sm: bool,
    pub app: &'a VasyanApp,
}

/// Wraps `content` inside a frosted Liquid Glass panel tinted by the current artwork.
pub fn liquid_glass_panel(app: &VasyanApp, radius: f32, content: impl IntoElement) -> gpui::Div {
    let tint_rgb = theme::blend_rgb(theme::BASE_BG_RGB, app.backdrop_rgb, 0.56);
    let top_rgb = theme::blend_rgb(tint_rgb, app.accent_rgb, 0.12);
    let bottom_rgb = theme::blend_rgb(theme::BASE_BG_RGB, app.backdrop_rgb, 0.40);

    div()
        .w_full()
        .rounded(px(radius))
        .relative()
        .overflow_hidden()
        .border_1()
        .border_color(theme::hex_alpha(0xFFFFFF, 0.14))
        .shadow(vec![
            BoxShadow {
                color: theme::hex_alpha(0x000000, 0.36),
                offset: point(px(0.0), px(12.0)),
                blur_radius: px(28.0),
                spread_radius: px(0.0),
            },
            BoxShadow {
                color: theme::hex_alpha(0x000000, 0.20),
                offset: point(px(0.0), px(2.0)),
                blur_radius: px(8.0),
                spread_radius: px(0.0),
            },
        ])
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(radius))
                .bg(gpui::backdrop_blur(theme::rgb_f32(tint_rgb, 0.34), 26.0)),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(radius))
                .bg(linear_gradient(
                    160.0,
                    linear_color_stop(theme::rgb_f32(top_rgb, 0.18), 0.0),
                    linear_color_stop(theme::rgb_f32(bottom_rgb, 0.32), 1.0),
                )),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(radius * 2.0))
                .rounded_t(px(radius))
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.13), 0.0),
                    linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.0), 0.55),
                )),
        )
        .child(div().relative().w_full().child(content))
}

/// Renders a pill-shaped (`rounded_full`) interactive button in the Liquid Glass style
/// (backdrop blur, adaptive cover-tinted gradient sheen, top specular rim, and subtle border).
pub fn render_glass_pill(
    opts: GlassPill<'_>,
    cx: &Context<VasyanApp>,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let app = opts.app;
    let h = app.hover_val(opts.hover_key);
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let tint_rgb = theme::blend_rgb(theme::BASE_BG_RGB, app.backdrop_rgb, 0.54);
    let top_rgb = theme::blend_rgb(tint_rgb, app.accent_rgb, if opts.active { 0.38 } else { 0.12 });
    let bottom_rgb = theme::blend_rgb(theme::BASE_BG_RGB, app.backdrop_rgb, 0.38);

    let blur_bg = if opts.active {
        accent.opacity(0.32 + 0.10 * h)
    } else {
        theme::rgb_f32(tint_rgb, 0.28 + 0.10 * h)
    };
    let sheen_top = if opts.active {
        accent.opacity(0.36 + 0.10 * h)
    } else {
        theme::rgb_f32(top_rgb, 0.16 + 0.08 * h)
    };
    let sheen_bottom = if opts.active {
        theme::rgb_f32(top_rgb, 0.44)
    } else {
        theme::rgb_f32(bottom_rgb, 0.30 + 0.08 * h)
    };
    let specular_alpha = if opts.active {
        0.24 + 0.06 * h
    } else {
        0.13 + 0.07 * h
    };
    let border_color = if opts.active {
        theme::hex_alpha(0xFFFFFF, 0.24 + 0.08 * h)
    } else {
        theme::hex_alpha(0xFFFFFF, 0.14 + 0.09 * h)
    };

    let fg = if opts.active || opts.icon.is_some() || h > 0.4 {
        theme::text_primary()
    } else {
        theme::text_secondary()
    };

    let mut label_row = div()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .gap_1p5()
        .font_family(FONT_FAMILY)
        .font_weight(if opts.active {
            gpui::FontWeight::SEMIBOLD
        } else {
            gpui::FontWeight::MEDIUM
        })
        .text_color(fg);

    if opts.text_sm {
        label_row = label_row.text_sm();
    } else {
        label_row = label_row.text_xs();
    }

    if let Some(icon_path) = opts.icon {
        label_row = label_row.child(icons::icon(icon_path, 14.0, fg));
    }
    label_row = label_row.child(opts.label);

    let hk = opts.hover_key;
    div()
        .id(opts.id)
        .h(px(opts.height))
        .px(px(opts.px_pad))
        .rounded_full()
        .relative()
        .overflow_hidden()
        .border_1()
        .border_color(border_color)
        .shadow(vec![BoxShadow {
            color: theme::hex_alpha(0x000000, 0.22),
            offset: point(px(0.0), px(4.0)),
            blur_radius: px(12.0),
            spread_radius: px(0.0),
        }])
        .active(|s| s.opacity(0.78))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .on_hover(cx.listener(move |this, hovered, window, cx| {
            this.set_hover(hk, *hovered, window, cx);
        }))
        .on_click(on_click)
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded_full()
                .bg(gpui::backdrop_blur(blur_bg, 20.0)),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded_full()
                .bg(linear_gradient(
                    170.0,
                    linear_color_stop(sheen_top, 0.0),
                    linear_color_stop(sheen_bottom, 1.0),
                )),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded_full()
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(theme::hex_alpha(0xFFFFFF, specular_alpha), 0.0),
                    linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.0), 0.54),
                )),
        )
        .child(label_row)
        .into_any_element()
}
