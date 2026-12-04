use crate::app::{RepeatMode, VasyanApp};
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use crate::views::components;
use gpui::{
    Animation, AnimationExt as _, AnyElement, BoxShadow, Context, MouseButton, ObjectFit, canvas,
    div, img, linear_color_stop, linear_gradient, point, prelude::*, pulsating_between, px,
};

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let current = app.current_track().cloned();
    let duration = app.duration_ms.max(1);
    let display_pos_ms = app.seek_preview_ms.unwrap_or(app.position_ms);
    let progress = (display_pos_ms as f32 / duration as f32).clamp(0.0, 1.0);
    let volume_pct = (app.volume * 100.0).round() as u32;
    let reduced = app.reduced_motion;

    let seek_bounds_cell = app.seek_bar_bounds.clone();
    let vol_bounds_cell = app.vol_bar_bounds.clone();

    let seek_hk = motion::hover_key("seek-bar");
    let seek_h = if app.dragging_seek {
        1.0
    } else {
        app.hover_val(seek_hk)
    };
    let vol_hk = motion::hover_key("volume-bar");
    let vol_h = if app.dragging_vol {
        1.0
    } else {
        app.hover_val(vol_hk)
    };
    let play_hk = motion::hover_key("btn-play-pause");
    let play_h = app.hover_val(play_hk);

    let seek_thumb_x = app.seek_bar_bounds.get().map(|b| {
        (f32::from(b.size.width) * progress - 6.0)
            .clamp(0.0, (f32::from(b.size.width) - 12.0).max(0.0))
    });
    let vol_thumb_x = app.vol_bar_bounds.get().map(|b| {
        (f32::from(b.size.width) * app.volume - 5.5)
            .clamp(0.0, (f32::from(b.size.width) - 11.0).max(0.0))
    });

    let blurred = app.current_blurred_cover();
    let bar_top_rgb = theme::blend_rgb(
        theme::blend_rgb(theme::BASE_BG_RGB, app.backdrop_rgb, 0.72),
        app.accent_rgb,
        0.12,
    );
    let bar_bottom_rgb = theme::blend_rgb(theme::BASE_BG_RGB, app.backdrop_rgb, 0.42);

    div()
        .w_full()
        .h(px(84.0))
        .flex_none()
        .rounded(px(22.0))
        .relative()
        .overflow_hidden()
        .border_1()
        .border_color(theme::hex_alpha(0xFFFFFF, 0.13))
        .shadow(vec![BoxShadow {
            color: theme::hex_alpha(0x000000, 0.42),
            offset: point(px(0.0), px(10.0)),
            blur_radius: px(28.0),
            spread_radius: px(0.0),
        }])
        .when_some(blurred, |el, blur_img| {
            el.child(
                img(blur_img)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(22.0))
                    .object_fit(ObjectFit::Fill)
                    .opacity(0.32),
            )
        })
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(22.0))
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(theme::rgb_f32(bar_top_rgb, 0.78), 0.0),
                    linear_color_stop(theme::rgb_f32(bar_bottom_rgb, 0.88), 1.0),
                )),
        )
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
                    linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.10), 0.0),
                    linear_color_stop(theme::hex_alpha(0xFFFFFF, 0.0), 0.45),
                )),
        )
        .child(
            div()
                .relative()
                .size_full()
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
                        let just_liked = !reduced
                            && is_liked
                            && app.last_liked_track_id.as_deref() == Some(track.id.as_str());
                        let like_gen = app.like_anim_gen;
                        let info_hk = motion::hover_key("player-track-info");
                        let info_h = app.hover_val(info_hk);
                        let like_hk = motion::hover_key("player-like-btn");
                        let like_h = app.hover_val(like_hk);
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
                                    .bg(theme::hex_alpha(0xFFFFFF, 0.08 * info_h))
                                    .active(|s| s.opacity(0.82))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .gap_2p5()
                                    .on_hover(cx.listener(move |this, hovered, window, cx| {
                                        this.set_hover(info_hk, *hovered, window, cx);
                                    }))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_now_playing(cx);
                                    }))
                                    .child(if reduced {
                                        components::render_cover(cover, 46.0, 10.0)
                                    } else {
                                        div()
                                            .child(components::render_cover(cover, 46.0, 10.0))
                                            .with_animation(
                                                ("bar-cover-fade", app.track_anim_gen),
                                                Animation::new(motion::DURATION_NORMAL)
                                                    .with_easing(motion::ease_out_strong),
                                                |el, t| el.opacity(0.30 + 0.70 * t),
                                            )
                                            .into_any_element()
                                    })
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
                                    .bg(theme::hex_alpha(0xFFFFFF, 0.11 * like_h))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .active(|s| s.opacity(0.70))
                                    .on_hover(cx.listener(move |this, hovered, window, cx| {
                                        this.set_hover(like_hk, *hovered, window, cx);
                                    }))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.toggle_like(track_id.clone(), cx);
                                    }))
                                    .child({
                                        let heart = icons::icon(
                                            if is_liked {
                                                icons::HEART_FILL
                                            } else {
                                                icons::HEART_LINE
                                            },
                                            16.0,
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
                                                    ("player-like-pop", like_gen),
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
                .max_w(px(540.0))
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
                            app,
                            "btn-shuffle",
                            icons::SHUFFLE,
                            16.0,
                            app.is_shuffled,
                            true,
                            accent,
                            cx,
                            cx.listener(|this, _, _, cx| {
                                this.toggle_shuffle(cx);
                            }),
                        ))
                        .child(ctrl_btn(
                            app,
                            "btn-prev",
                            icons::PREV,
                            17.0,
                            false,
                            false,
                            accent,
                            cx,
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
                                .bg(theme::text_primary().opacity(1.0 - 0.10 * play_h))
                                .text_color(theme::base_bg())
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .active(|s| s.opacity(0.78))
                                .on_hover(cx.listener(move |this, hovered, window, cx| {
                                    this.set_hover(play_hk, *hovered, window, cx);
                                }))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_play_pause(cx);
                                }))
                                .child({
                                    let icon_el: AnyElement = if app.is_buffering {
                                        let dot = div()
                                            .w(px(10.0))
                                            .h(px(10.0))
                                            .rounded_full()
                                            .bg(theme::base_bg());
                                        if reduced {
                                            dot.opacity(0.65).into_any_element()
                                        } else {
                                            dot.with_animation(
                                                "buffering-pulse",
                                                Animation::new(motion::DURATION_BUFFERING)
                                                    .repeat()
                                                    .with_easing(pulsating_between(0.3, 1.0)),
                                                |el, t| el.opacity(t),
                                            )
                                            .into_any_element()
                                        }
                                    } else if app.is_playing {
                                        icons::icon(icons::PAUSE, 16.0, theme::base_bg())
                                            .into_any_element()
                                    } else {
                                        icons::icon(icons::PLAY, 16.0, theme::base_bg())
                                            .into_any_element()
                                    };
                                    if reduced {
                                        icon_el
                                    } else {
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(icon_el)
                                            .with_animation(
                                                ("play-state-fade", app.play_state_gen),
                                                Animation::new(motion::DURATION_FAST)
                                                    .with_easing(motion::ease_out_strong),
                                                |el, t| el.opacity(0.35 + 0.65 * t),
                                            )
                                            .into_any_element()
                                    }
                                }),
                        )
                        .child(ctrl_btn(
                            app,
                            "btn-next",
                            icons::NEXT,
                            17.0,
                            false,
                            false,
                            accent,
                            cx,
                            cx.listener(|this, _, _, cx| {
                                this.next_track(cx);
                            }),
                        ))
                        .child(ctrl_btn(
                            app,
                            "btn-repeat",
                            match app.repeat_mode {
                                RepeatMode::One => icons::REPEAT_ONE,
                                _ => icons::REPEAT,
                            },
                            16.0,
                            app.repeat_mode != RepeatMode::Off,
                            true,
                            accent,
                            cx,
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
                                .text_color(if app.dragging_seek {
                                    theme::text_primary()
                                } else {
                                    theme::text_muted()
                                })
                                .child(theme::format_duration(display_pos_ms)),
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
                                .on_hover(cx.listener(move |this, hovered, window, cx| {
                                    this.set_hover(seek_hk, *hovered, window, cx);
                                }))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                                        cx.stop_propagation();
                                        this.dragging_seek = true;
                                        this.update_seek_preview_from_x(ev.position.x, cx);
                                    }),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .h(px(4.0 + 2.0 * seek_h))
                                        .rounded_full()
                                        .bg(theme::hex_alpha(0xFFFFFF, 0.14 + 0.06 * seek_h))
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h_full()
                                                .w(gpui::relative(progress))
                                                .rounded_full()
                                                .bg(accent),
                                        ),
                                )
                                .when_some(seek_thumb_x, |el, tx| {
                                    el.when(seek_h > 0.02, |el| {
                                        el.child(
                                            div()
                                                .absolute()
                                                .left(px(tx))
                                                .top(px(3.0))
                                                .w(px(12.0))
                                                .h(px(12.0))
                                                .rounded_full()
                                                .bg(theme::text_primary())
                                                .opacity(seek_h),
                                        )
                                    })
                                })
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
                .w(px(236.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_end()
                .gap_2p5()
                .child(ctrl_btn(
                    app,
                    "btn-lyrics",
                    icons::LYRICS,
                    16.0,
                    app.now_playing_open,
                    true,
                    accent,
                    cx,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_now_playing(cx);
                    }),
                ))
                .child(ctrl_btn(
                    app,
                    "btn-queue-bar",
                    icons::QUEUE,
                    16.0,
                    app.queue_open,
                    true,
                    accent,
                    cx,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_queue(cx);
                    }),
                ))
                .child(icons::icon(
                    if app.volume <= 0.001 {
                        icons::VOLUME_MUTE
                    } else {
                        icons::VOLUME
                    },
                    16.0,
                    theme::text_secondary(),
                ))
                .child(
                    div()
                        .id("volume-bar")
                        .w(px(86.0))
                        .h(px(18.0))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .relative()
                        .on_hover(cx.listener(move |this, hovered, window, cx| {
                            this.set_hover(vol_hk, *hovered, window, cx);
                        }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                this.dragging_vol = true;
                                this.update_vol_from_x(ev.position.x, cx);
                            }),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(4.0 + 2.0 * vol_h))
                                .rounded_full()
                                .bg(theme::hex_alpha(0xFFFFFF, 0.14 + 0.06 * vol_h))
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative(app.volume))
                                        .rounded_full()
                                        .bg(accent),
                                ),
                        )
                        .when_some(vol_thumb_x, |el, tx| {
                            el.when(vol_h > 0.02, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .left(px(tx))
                                        .top(px(3.5))
                                        .w(px(11.0))
                                        .h(px(11.0))
                                        .rounded_full()
                                        .bg(theme::text_primary())
                                        .opacity(vol_h),
                                )
                            })
                        })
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
                        .text_color(if app.dragging_vol {
                            theme::text_primary()
                        } else {
                            theme::text_muted()
                        })
                        .child(format!("{volume_pct}%")),
                ),
        ),
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn ctrl_btn(
    app: &VasyanApp,
    id: &'static str,
    icon_path: &'static str,
    icon_size: f32,
    active: bool,
    show_dot: bool,
    accent: gpui::Hsla,
    cx: &Context<VasyanApp>,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let hk = motion::hover_key(id);
    let h = app.hover_val(hk);
    let bg = if active {
        accent.opacity(0.20 + 0.08 * h)
    } else {
        theme::hex_alpha(0xFFFFFF, 0.11 * h)
    };
    div()
        .id(id)
        .w(px(34.0))
        .h(px(34.0))
        .rounded_full()
        .bg(bg)
        .active(|s| s.bg(theme::hex_alpha(0xFFFFFF, 0.16)).opacity(0.78))
        .cursor_pointer()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(2.0))
        .on_hover(cx.listener(move |this, hovered, window, cx| {
            this.set_hover(hk, *hovered, window, cx);
        }))
        .on_click(on_click)
        .child(icons::icon(
            icon_path,
            icon_size,
            if active {
                accent
            } else if h > 0.35 {
                theme::text_primary()
            } else {
                theme::text_secondary()
            },
        ))
        .when(show_dot, |el| {
            el.child(
                div()
                    .w(px(4.0))
                    .h(px(4.0))
                    .rounded_full()
                    .bg(accent)
                    .opacity(if active { 1.0 } else { 0.0 }),
            )
        })
        .into_any_element()
}
