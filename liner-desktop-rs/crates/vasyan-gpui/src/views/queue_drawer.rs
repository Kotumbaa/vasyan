use crate::app::VasyanApp;
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use crate::views::components;
use gpui::{
    AnyElement, BoxShadow, Context, MouseButton, SharedString, div, linear_color_stop,
    linear_gradient, point, prelude::*, px,
};
use vasyan_core::models::Track;

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let close_hk = motion::hover_key("queue-close-btn");
    let close_h = app.hover_val(close_hk);

    let queue_tint_rgb = theme::blend_rgb(theme::BASE_BG_RGB, app.backdrop_rgb, 0.56);
    let queue_top_rgb = theme::blend_rgb(queue_tint_rgb, app.accent_rgb, 0.12);
    let queue_bottom_rgb = theme::blend_rgb(theme::BASE_BG_RGB, app.backdrop_rgb, 0.42);

    div()
        .id("queue-drawer")
        .occlude()
        .w(px(320.0))
        .h_full()
        .flex_none()
        .rounded(px(22.0))
        .relative()
        .overflow_hidden()
        .border_1()
        .border_color(theme::hex_alpha(0xFFFFFF, 0.14))
        .shadow(vec![
            BoxShadow {
                color: theme::hex_alpha(0x000000, 0.46),
                offset: point(px(-8.0), px(12.0)),
                blur_radius: px(32.0),
                spread_radius: px(0.0),
            },
            BoxShadow {
                color: theme::hex_alpha(0x000000, 0.24),
                offset: point(px(0.0), px(2.0)),
                blur_radius: px(8.0),
                spread_radius: px(0.0),
            },
        ])
        // Layer 1: Real-time GPU frosted backdrop blur
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(22.0))
                .bg(gpui::backdrop_blur(theme::rgb_f32(queue_tint_rgb, 0.38), 28.0)),
        )
        // Layer 2: Subtle adaptive Liquid Glass sheen tinted by current cover art
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(22.0))
                .bg(linear_gradient(
                    160.0,
                    linear_color_stop(theme::rgb_f32(queue_top_rgb, 0.22), 0.0),
                    linear_color_stop(theme::rgb_f32(queue_bottom_rgb, 0.36), 1.0),
                )),
        )
        // Layer 3: Top specular rim (>= 2*radius = 44px so corner rounding stays smooth)
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(44.0))
                .rounded_t(px(22.0))
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.13), 0.0),
                    linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.0), 0.55),
                )),
        )
        // Layer 4: Content
        .child(
            div()
                .relative()
                .size_full()
                .p_3p5()
                .flex()
                .flex_col()
                .gap_3()
                .font_family(FONT_FAMILY)
                .child(
                    div()
                        .px_1p5()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::text_primary())
                                .child(format!("Очередь ({})", app.queue.len())),
                        )
                        .child(
                            div()
                                .id("queue-close-btn")
                                .w(px(28.0))
                                .h(px(28.0))
                                .rounded_full()
                                .bg(theme::hex_alpha(0xFFFFFF, 0.08 + 0.10 * close_h))
                                .active(|s| s.opacity(0.72))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .on_hover(cx.listener(move |this, hovered, window, cx| {
                                    this.set_hover(close_hk, *hovered, window, cx);
                                }))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_queue(cx);
                                }))
                                .child(icons::icon(
                                    icons::WIN_CLOSE,
                                    13.0,
                                    if close_h > 0.3 {
                                        theme::text_primary()
                                    } else {
                                        theme::text_secondary()
                                    },
                                )),
                        ),
                )
                .child(
                    div()
                        .id("queue-scroll")
                        .track_scroll(&app.queue_scroll.handle)
                        .on_scroll_wheel(cx.listener(|this, ev, _, cx| {
                            cx.stop_propagation();
                            this.queue_scroll.on_wheel(ev, this.reduced_motion);
                            cx.notify();
                        }))
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .overflow_y_scroll()
                        .pr_1()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .when(app.queue.is_empty(), |el| {
                            el.child(
                                div()
                                    .py_6()
                                    .px_1p5()
                                    .text_xs()
                                    .text_color(theme::text_muted())
                                    .child("Очередь пуста"),
                            )
                        })
                        .children(app.queue.iter().enumerate().map(|(idx, track)| {
                            render_queue_row(app, track, idx, accent, cx)
                        })),
                ),
        )
        .into_any_element()
}

fn render_queue_row(
    app: &VasyanApp,
    track: &Track,
    idx: usize,
    accent: gpui::Hsla,
    cx: &Context<VasyanApp>,
) -> AnyElement {
    let row_id = format!("q-{idx}");
    let is_active = app.current_index == Some(idx);
    let is_liked = app.liked_ids.contains(&track.id);
    let cover = app.cover_for_track(track);
    let cover_fade_key = app.cover_fade_key(track, &row_id);
    let track_id_for_like = track.id.clone();

    let row_hk = motion::hover_key(&row_id);
    let row_h = app.hover_val(row_hk);
    let like_id = format!("{row_id}-like");
    let like_hk = motion::hover_key(&like_id);
    let like_h = app.hover_val(like_hk);

    let dur_text = if track.duration_ms > 0 {
        theme::format_duration(track.duration_ms)
    } else {
        String::new()
    };

    div()
        .id(SharedString::from(row_id))
        .w_full()
        .px_2()
        .py_1p5()
        .rounded_xl()
        .bg(if is_active {
            accent.opacity(0.20 + 0.08 * row_h)
        } else {
            theme::hex_alpha(0xFFFFFF, 0.08 * row_h)
        })
        .active(|s| s.opacity(0.84))
        .cursor_pointer()
        .flex()
        .items_center()
        .gap_2p5()
        .on_hover(cx.listener(move |this, hovered, window, cx| {
            this.set_hover(row_hk, *hovered, window, cx);
        }))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.play_index(idx, cx);
        }))
        .child(components::render_cover_animated(cover, 40.0, 9.0, cover_fade_key))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(if is_active {
                            accent
                        } else {
                            theme::text_primary()
                        })
                        .line_clamp(1)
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
                .gap_1()
                .flex_none()
                .child(
                    div()
                        .id(SharedString::from(like_id))
                        .w(px(26.0))
                        .h(px(26.0))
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
                        .child(icons::icon(
                            if is_liked {
                                icons::HEART_FILL
                            } else {
                                icons::HEART_LINE
                            },
                            14.0,
                            if is_liked {
                                accent
                            } else if like_h > 0.3 {
                                theme::text_primary()
                            } else {
                                theme::text_muted()
                            },
                        )),
                )
                .when(!dur_text.is_empty(), |el| {
                    el.child(
                        div()
                            .w(px(34.0))
                            .text_right()
                            .text_xs()
                            .text_color(theme::text_muted())
                            .child(dur_text),
                    )
                }),
        )
        .into_any_element()
}
