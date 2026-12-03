use crate::app::VasyanApp;
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use gpui::{
    Animation, AnimationExt as _, AnyElement, Context, Hsla, MouseButton, RenderImage,
    SharedString, Window, WindowControlArea, div, img, prelude::*, px,
};
use std::sync::Arc;
use vasyan_core::models::Track;

#[derive(Clone, Copy)]
pub enum TrackClickAction {
    PlayIndexInQueue(usize),
    PlayPopular(usize),
    PlayLiked(usize),
    PlayPlaylist(usize),
    PlaySearch(usize),
    PlayMix(usize, usize),
}

pub fn titlebar_controls(_window: &Window) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_1()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(window_btn(
            "win-min",
            icons::WIN_MIN,
            false,
            WindowControlArea::Min,
            |_, window, _| {
                window.minimize_window();
            },
        ))
        .child(window_btn(
            "win-max",
            icons::WIN_MAX,
            false,
            WindowControlArea::Max,
            |_, window, _| {
                window.zoom_window();
            },
        ))
        .child(window_btn(
            "win-close",
            icons::WIN_CLOSE,
            true,
            WindowControlArea::Close,
            |_, window, _| {
                window.remove_window();
            },
        ))
        .into_any_element()
}

fn window_btn(
    id: &'static str,
    icon_path: &'static str,
    is_close: bool,
    area: WindowControlArea,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let hover_bg = if is_close {
        theme::hex_alpha(0xD94848, 0.85)
    } else {
        theme::hex_alpha(0xFFFFFF, 0.12)
    };
    div()
        .id(id)
        .window_control_area(area)
        .w(px(34.0))
        .h(px(28.0))
        .rounded_lg()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .on_click(on_click)
        .child(icons::icon(icon_path, 14.0, theme::text_secondary()))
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

    let row_bg = if is_active {
        accent.opacity(0.18)
    } else {
        theme::hex_alpha(0xFFFFFF, 0.0)
    };
    let hover_bg = if is_active {
        accent.opacity(0.24)
    } else {
        theme::hex_alpha(0xFFFFFF, 0.07)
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
        .hover(move |s| s.bg(hover_bg))
        .active(|s| s.opacity(0.84))
        .cursor_pointer()
        .flex()
        .items_center()
        .gap_3()
        .font_family(FONT_FAMILY)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.handle_track_click(action, cx);
        }))
        .child(render_cover_animated(cover, 44.0, 10.0, cover_fade_key))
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
                        .line_clamp(2)
                        .child(track.title.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_secondary())
                        .line_clamp(1)
                        .child(track.artist_names()),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .flex_none()
                .child(
                    div()
                        .id(SharedString::from(format!("{row_id}-like")))
                        .w(px(30.0))
                        .h(px(30.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::hex_alpha(0xFFFFFF, 0.10)))
                        .active(|s| s.opacity(0.70))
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
                            .w(px(42.0))
                            .text_right()
                            .text_xs()
                            .text_color(theme::text_muted())
                            .child(dur_text),
                    )
                }),
        )
        .into_any_element()
}
