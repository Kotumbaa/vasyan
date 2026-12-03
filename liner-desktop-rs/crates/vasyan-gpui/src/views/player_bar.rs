use crate::app::{RepeatMode, VasyanApp};
use crate::theme::{self, FONT_FAMILY};
use crate::views::components;
use gpui::{AnyElement, Context, MouseButton, canvas, div, prelude::*, px};

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let current = app.current_track().cloned();
    let duration = app.duration_ms.max(1);
    let progress = (app.position_ms as f32 / duration as f32).clamp(0.0, 1.0);
    let volume_pct = (app.volume * 100.0).round() as u32;

    let seek_bounds_cell = app.seek_bar_bounds.clone();
    let vol_bounds_cell = app.vol_bar_bounds.clone();

    div()
        .w_full()
        .h(px(84.0))
        .flex_none()
        .rounded_2xl()
        .bg(theme::surface_glass(0.84))
        .px_4()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .font_family(FONT_FAMILY)
        // Left: current track info + like
        .child(
            div()
                .w(px(280.0))
                .flex_none()
                .flex()
                .items_center()
                .gap_3()
                .child(match current.as_ref() {
                    Some(track) => {
                        let cover = app.cover_for_track(track);
                        let is_liked = app.liked_ids.contains(&track.id);
                        let track_id = track.id.clone();
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .child(
                                div()
                                    .id("player-track-info")
                                    .flex_1()
                                    .min_w_0()
                                    .px_1p5()
                                    .py_1()
                                    .rounded_xl()
                                    .hover(|s| s.bg(theme::hex_alpha(0xFFFFFF, 0.07)))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .gap_2p5()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_now_playing(cx);
                                    }))
                                    .child(components::render_cover(cover, 46.0, 10.0))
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
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(theme::text_primary())
                                                    .line_clamp(1)
                                                    .child(track.title.clone()),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(theme::text_secondary())
                                                            .line_clamp(1)
                                                            .child(track.artist_names()),
                                                    )
                                                    .when(!app.stream_source_label.is_empty(), |el| {
                                                        el.child(
                                                            div()
                                                                .px_1p5()
                                                                .rounded_md()
                                                                .bg(theme::surface_elevated(0.85))
                                                                .text_xs()
                                                                .text_color(theme::text_muted())
                                                                .child(
                                                                    app.stream_source_label.clone(),
                                                                ),
                                                        )
                                                    }),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .id("player-like-btn")
                                    .w(px(32.0))
                                    .h(px(32.0))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_sm()
                                    .cursor_pointer()
                                    .text_color(if is_liked {
                                        accent
                                    } else {
                                        theme::text_muted()
                                    })
                                    .hover(|s| s.bg(theme::hex_alpha(0xFFFFFF, 0.10)))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.toggle_like(track_id.clone(), cx);
                                    }))
                                    .child(if is_liked { "♥" } else { "♡" }),
                            )
                            .into_any_element()
                    }
                    None => div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child("Выберите трек для воспроизведения")
                        .into_any_element(),
                }),
        )
        // Center: playback controls + seek bar
        .child(
            div()
                .flex_1()
                .max_w(px(520.0))
                .flex()
                .flex_col()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(ctrl_btn(
                            "btn-shuffle",
                            "⇄",
                            app.is_shuffled,
                            accent,
                            cx.listener(|this, _, _, cx| {
                                this.toggle_shuffle(cx);
                            }),
                        ))
                        .child(ctrl_btn(
                            "btn-prev",
                            "⏮",
                            false,
                            accent,
                            cx.listener(|this, _, _, cx| {
                                this.prev_track(cx);
                            }),
                        ))
                        .child(
                            div()
                                .id("btn-play-pause")
                                .w(px(38.0))
                                .h(px(38.0))
                                .rounded_full()
                                .bg(theme::text_primary())
                                .text_color(theme::base_bg())
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_sm()
                                .font_weight(gpui::FontWeight::BOLD)
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.90))
                                .active(|s| s.opacity(0.80))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_play_pause(cx);
                                }))
                                .child(if app.is_buffering {
                                    "…"
                                } else if app.is_playing {
                                    "⏸"
                                } else {
                                    "▶"
                                }),
                        )
                        .child(ctrl_btn(
                            "btn-next",
                            "⏭",
                            false,
                            accent,
                            cx.listener(|this, _, _, cx| {
                                this.next_track(cx);
                            }),
                        ))
                        .child(ctrl_btn(
                            "btn-repeat",
                            match app.repeat_mode {
                                RepeatMode::One => "↻¹",
                                _ => "↻",
                            },
                            app.repeat_mode != RepeatMode::Off,
                            accent,
                            cx.listener(|this, _, _, cx| {
                                this.cycle_repeat(cx);
                            }),
                        )),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .child(
                            div()
                                .w(px(38.0))
                                .text_right()
                                .text_xs()
                                .text_color(theme::text_muted())
                                .child(theme::format_duration(app.position_ms)),
                        )
                        .child(
                            div()
                                .id("seek-bar")
                                .flex_1()
                                .h(px(18.0))
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .relative()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                                        if let Some(bounds) = this.seek_bar_bounds.get() {
                                            let w = f32::from(bounds.size.width).max(1.0);
                                            let x = f32::from(ev.position.x - bounds.left());
                                            let ratio = (x / w).clamp(0.0, 1.0);
                                            let target =
                                                ((this.duration_ms as f64) * (ratio as f64)) as u64;
                                            this.seek_to(target, cx);
                                        }
                                    }),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .h(px(5.0))
                                        .rounded_full()
                                        .bg(theme::hex_alpha(0xFFFFFF, 0.14))
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h_full()
                                                .w(gpui::relative(progress))
                                                .rounded_full()
                                                .bg(accent),
                                        ),
                                )
                                .child(
                                    canvas(
                                        move |bounds, _, _| {
                                            seek_bounds_cell.set(Some(bounds));
                                        },
                                        |_, _, _, _| {},
                                    )
                                    .absolute()
                                    .size_full(),
                                ),
                        )
                        .child(
                            div()
                                .w(px(38.0))
                                .text_xs()
                                .text_color(theme::text_muted())
                                .child(theme::format_duration(app.duration_ms)),
                        ),
                ),
        )
        // Right: lyrics, queue, volume
        .child(
            div()
                .w(px(230.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_end()
                .gap_2p5()
                .child(ctrl_btn(
                    "btn-lyrics",
                    "♪",
                    app.now_playing_open,
                    accent,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_now_playing(cx);
                    }),
                ))
                .child(ctrl_btn(
                    "btn-queue-bar",
                    "≡",
                    app.queue_open,
                    accent,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_queue(cx);
                    }),
                ))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_secondary())
                        .child("🔊"),
                )
                .child(
                    div()
                        .id("volume-bar")
                        .w(px(86.0))
                        .h(px(18.0))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .relative()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                                if let Some(bounds) = this.vol_bar_bounds.get() {
                                    let w = f32::from(bounds.size.width).max(1.0);
                                    let x = f32::from(ev.position.x - bounds.left());
                                    this.set_volume((x / w).clamp(0.0, 1.0), cx);
                                }
                            }),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(5.0))
                                .rounded_full()
                                .bg(theme::hex_alpha(0xFFFFFF, 0.14))
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative(app.volume))
                                        .rounded_full()
                                        .bg(accent),
                                ),
                        )
                        .child(
                            canvas(
                                move |bounds, _, _| {
                                    vol_bounds_cell.set(Some(bounds));
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .size_full(),
                        ),
                )
                .child(
                    div()
                        .w(px(32.0))
                        .text_right()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(format!("{volume_pct}%")),
                ),
        )
        .into_any_element()
}

fn ctrl_btn(
    id: &'static str,
    label: &'static str,
    active: bool,
    accent: gpui::Hsla,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .w(px(32.0))
        .h(px(32.0))
        .rounded_full()
        .bg(if active {
            accent.opacity(0.22)
        } else {
            theme::hex_alpha(0xFFFFFF, 0.0)
        })
        .hover(|s| s.bg(theme::hex_alpha(0xFFFFFF, 0.10)))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .text_sm()
        .text_color(if active {
            accent
        } else {
            theme::text_secondary()
        })
        .on_click(on_click)
        .child(label)
        .into_any_element()
}
