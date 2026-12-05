use crate::app::VasyanApp;
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY, FONT_META};
use crate::views::components;
use crate::views::feedback::StatusMessage;
use crate::views::icon_button::{IconButton, IconButtonVariant};
use crate::views::surface::GlassSurface;
use gpui::{AnyElement, Context, SharedString, div, prelude::*, px, uniform_list};
use std::ops::Range;
use vasyan_core::models::Track;

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    GlassSurface::liquid(22.0)
        .occlude("queue-drawer")
        .w_px(320.0)
        .h_full()
        .flex_none()
        .blur_radius(28.0)
        .tint_alpha(0.38)
        .shadow_offset_x(-8.0)
        .render(
            app,
            div()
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
                            IconButton::new("queue-close-btn", icons::WIN_CLOSE)
                                .size(28.0)
                                .icon_size(13.0)
                                .variant(IconButtonVariant::Subtle)
                                .render(
                                    app,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.toggle_queue(cx);
                                    }),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .overflow_hidden()
                        .when(app.queue.is_empty(), |el| {
                            el.child(StatusMessage::compact("Очередь пуста"))
                        })
                        .when(!app.queue.is_empty(), |el| {
                            el.child(
                                uniform_list(
                                    "queue-scroll",
                                    app.queue.len(),
                                    cx.processor(|this, range: Range<usize>, _window, cx| {
                                        let accent = theme::rgb_f32(this.accent_rgb, 1.0);
                                        range
                                            .filter_map(|idx| {
                                                this.queue.get(idx).map(|track| {
                                                    div().w_full().pb(px(4.0)).child(
                                                        render_queue_row(
                                                            this, track, idx, accent, cx,
                                                        ),
                                                    )
                                                })
                                            })
                                            .collect::<Vec<_>>()
                                    }),
                                )
                                .track_scroll(app.queue_scroll.uniform.clone())
                                .on_scroll_wheel(cx.listener(|this, ev, _, cx| {
                                    cx.stop_propagation();
                                    this.queue_scroll.on_wheel(ev, this.reduced_motion);
                                    cx.notify();
                                }))
                                .size_full()
                                .pr_1(),
                            )
                        }),
                ),
        )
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
                        .font_family(FONT_META)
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
                    IconButton::new(
                        like_id,
                        if is_liked {
                            icons::HEART_FILL
                        } else {
                            icons::HEART_LINE
                        },
                    )
                    .size(26.0)
                    .icon_size(14.0)
                    .stop_propagation()
                    .icon_color(if is_liked {
                        accent
                    } else if like_h > 0.3 {
                        theme::text_primary()
                    } else {
                        theme::text_muted()
                    })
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
                            .w(px(34.0))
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
