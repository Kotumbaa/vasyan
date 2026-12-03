use crate::app::VasyanApp;
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use crate::views::components;
use gpui::{Animation, AnimationExt as _, AnyElement, Context, SharedString, div, prelude::*, px};

pub fn active_lyric_index(app: &VasyanApp) -> Option<usize> {
    let pos = app.position_ms;
    let mut active = None;
    for (idx, line) in app.lyrics_lines.iter().enumerate() {
        if let Some(ms) = line.time_ms {
            if ms <= pos + 180 {
                active = Some(idx);
            } else {
                break;
            }
        }
    }
    active
}

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let Some(track) = app.current_track().cloned() else {
        return div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .font_family(FONT_FAMILY)
            .text_sm()
            .text_color(theme::text_muted())
            .child("Сейчас ничего не играет")
            .into_any_element();
    };

    let cover = app.cover_for_track(&track);
    let is_liked = app.liked_ids.contains(&track.id);
    let track_id = track.id.clone();
    let active_idx = active_lyric_index(app);
    let prev_active_idx = app.prev_active_lyric;
    let track_gen = app.track_anim_gen;
    let lyric_gen = app.lyric_anim_gen;
    let reduced = app.reduced_motion;

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap_5()
        .font_family(FONT_FAMILY)
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .id("np-back-btn")
                        .px_3p5()
                        .h(px(34.0))
                        .rounded_full()
                        .bg(theme::surface_elevated(0.75))
                        .hover(|s| s.bg(theme::surface_elevated(0.95)))
                        .active(|s| s.opacity(0.78))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap_1()
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme::text_primary())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.close_now_playing(cx);
                        }))
                        .child(icons::icon(icons::CHEVRON_LEFT, 14.0, theme::text_primary()))
                        .child("Назад"),
                )
                .child(
                    div()
                        .text_base()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme::text_primary())
                        .child("Сейчас играет"),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .gap_8()
                .items_center()
                .child(
                    div()
                        .w(px(300.0))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .child(if reduced {
                            components::render_cover(cover, 280.0, 22.0)
                        } else {
                            div()
                                .child(components::render_cover(cover, 280.0, 22.0))
                                .with_animation(
                                    ("np-cover-fade", track_gen),
                                    Animation::new(motion::DURATION_NORMAL)
                                        .with_easing(motion::ease_out_strong),
                                    |el, t| el.opacity(0.28 + 0.72 * t),
                                )
                                .into_any_element()
                        })
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xl()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(theme::text_primary())
                                        .child(track.title.clone()),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(theme::text_secondary())
                                        .child(track.artist_names()),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2p5()
                                .when(!app.stream_source_label.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .px_2p5()
                                            .py_1()
                                            .rounded_full()
                                            .bg(theme::surface_elevated(0.80))
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme::text_secondary())
                                            .child(app.stream_source_label.clone()),
                                    )
                                })
                                .child(
                                    div()
                                        .id("np-like-btn")
                                        .w(px(34.0))
                                        .h(px(34.0))
                                        .rounded_full()
                                        .bg(theme::surface_elevated(0.75))
                                        .hover(|s| s.bg(theme::surface_elevated(0.95)))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.toggle_like(track_id.clone(), cx);
                                        }))
                                        .child(icons::icon(
                                            if is_liked {
                                                icons::HEART_FILL
                                            } else {
                                                icons::HEART_LINE
                                            },
                                            16.0,
                                            if is_liked {
                                                accent
                                            } else {
                                                theme::text_secondary()
                                            },
                                        )),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .h_full()
                        .min_h_0()
                        .rounded_2xl()
                        .bg(theme::surface_glass(0.55))
                        .p_5()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::text_secondary())
                                .child("Текст песни"),
                        )
                        .child(
                            div()
                                .id("lyrics-scroll")
                                .track_scroll(&app.lyrics_scroll.handle)
                                .on_scroll_wheel(cx.listener(|this, ev, _, cx| {
                                    cx.stop_propagation();
                                    this.lyrics_scroll.on_wheel(ev, this.reduced_motion);
                                    this.wake_ticker();
                                    cx.notify();
                                }))
                                .flex_1()
                                .min_h_0()
                                .w_full()
                                .overflow_y_scroll()
                                .pr_2()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .when(app.lyrics_loading, |el| {
                                    el.child(
                                        div()
                                            .py_6()
                                            .text_sm()
                                            .text_color(theme::text_muted())
                                            .child("Поиск текста песни..."),
                                    )
                                })
                                .when_some(app.lyrics_error.as_ref(), |el, err| {
                                    el.child(
                                        div()
                                            .py_6()
                                            .text_sm()
                                            .text_color(theme::text_muted())
                                            .child(err.clone()),
                                    )
                                })
                                .when(
                                    !app.lyrics_loading
                                        && app.lyrics_error.is_none()
                                        && app.lyrics_lines.is_empty(),
                                    |el| {
                                        el.child(
                                            div()
                                                .py_6()
                                                .text_sm()
                                                .text_color(theme::text_muted())
                                                .child("Текст песни не найден"),
                                        )
                                    },
                                )
                                .children(app.lyrics_lines.iter().enumerate().map(|(idx, line)| {
                                    let is_active = active_idx == Some(idx);
                                    let is_past = active_idx.map(|a| idx < a).unwrap_or(false);
                                    let target_ms = line.time_ms;
                                    let color = if is_active {
                                        theme::text_primary()
                                    } else if is_past {
                                        theme::text_secondary().opacity(0.60)
                                    } else {
                                        theme::text_secondary()
                                    };
                                    let is_prev_active =
                                        !is_active && prev_active_idx == Some(idx);
                                    let row = div()
                                        .id(SharedString::from(format!("lyric-{idx}")))
                                        .w_full()
                                        .px_3()
                                        .py_1p5()
                                        .rounded_xl()
                                        .when(target_ms.is_some(), |el| {
                                            let ms = target_ms.unwrap_or(0);
                                            el.cursor_pointer()
                                                .hover(|s| s.bg(theme::hex_alpha(0xFFFFFF, 0.08)))
                                                .active(|s| s.opacity(0.75))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.seek_to(ms, cx);
                                                }))
                                        })
                                        .text_lg()
                                        .font_weight(if is_active {
                                            gpui::FontWeight::BOLD
                                        } else {
                                            gpui::FontWeight::MEDIUM
                                        })
                                        .text_color(color)
                                        .child(line.text.clone());

                                    if is_active {
                                        if reduced {
                                            row.bg(accent.opacity(0.22)).into_any_element()
                                        } else {
                                            row.with_animation(
                                                ("lyric-active", lyric_gen),
                                                Animation::new(motion::DURATION_LYRICS)
                                                    .with_easing(motion::ease_out_strong),
                                                move |el, t| {
                                                    el.bg(accent.opacity(0.22 * t))
                                                        .opacity(0.62 + 0.38 * t)
                                                },
                                            )
                                            .into_any_element()
                                        }
                                    } else if is_prev_active && !reduced {
                                        row.with_animation(
                                            ("lyric-prev", lyric_gen),
                                            Animation::new(motion::DURATION_LYRICS)
                                                .with_easing(motion::ease_out_strong),
                                            move |el, t| el.bg(accent.opacity(0.22 * (1.0 - t))),
                                        )
                                        .into_any_element()
                                    } else {
                                        row.into_any_element()
                                    }
                                })),
                        ),
                ),
        )
        .into_any_element()
}
