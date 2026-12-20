use crate::app::{RepeatMode, VasyanApp};
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use crate::views::badge::Badge;
use crate::views::components;
use crate::views::icon_button::{IconButton, IconButtonVariant};
use crate::views::marquee::MarqueeText;
use crate::views::slider::GlassSlider;
use crate::views::surface::GlassSurface;
use gpui::{
    Animation, AnimationExt as _, AnyElement, Context, div, prelude::*, pulsating_between, px,
};

pub fn render(app: &VasyanApp, window: &gpui::Window, cx: &Context<VasyanApp>) -> AnyElement {
    let fullscreen = window.is_fullscreen();
    let viewport = f32::from(window.viewport_size().width);
    let compact = viewport < 800.0;
    let volume_width = if compact { 52.0 } else { 86.0 };
    let show_percentage = viewport >= 680.0;
    // Five fixed-size buttons, four mode gaps and one gap before the slider.
    let controls_width = 5.0 * 34.0 + 4.0 * 4.0 + 8.0 + volume_width
        + if show_percentage { 40.0 } else { 0.0 };
    // Reserve room for the transport controls, outer margins and padding.
    let reserved = if compact { 256.0 } else { 328.0 };
    let info_width = (viewport - controls_width - reserved).clamp(112.0, 280.0);
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let current = app.current_track().cloned();
    let duration = app.duration_ms.max(1);
    let display_pos_ms = app.seek_preview_ms.unwrap_or(app.position_ms);
    let progress = (display_pos_ms as f32 / duration as f32).clamp(0.0, 1.0);
    let volume_pct = (app.volume * 100.0).round() as u32;
    let reduced = app.reduced_motion;

    let seek_bounds_cell = app.seek_bar_bounds.clone();
    let vol_bounds_cell = app.vol_bar_bounds.clone();

    GlassSurface::liquid(22.0)
        .occlude("player-bar")
        .w_full()
        .h_px(84.0)
        .flex_none()
        .blur_radius(28.0)
        .border_alpha(0.13)
        .render(
            app,
            div()
                .size_full()
                .px(px(if compact { 6.0 } else { 16.0 }))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(if compact { 6.0 } else { 16.0 }))
                .font_family(FONT_FAMILY)
        // Left: current track info + like
        .child(
            div()
                .w(px(info_width))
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
                                                MarqueeText::new(
                                                    "bar-title",
                                                    track.title.clone(),
                                                    theme::TEXT_BODY,
                                                    theme::text_primary(),
                                                )
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .render(app, cx),
                                            )
                                            .child(
                                                div()
                                                    .w_full()
                                                    .min_w_0()
                                                    .flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .child(
                                                        div().flex_1().min_w_0().child(
                                                            MarqueeText::new(
                                                                "bar-artist",
                                                                track.artist_names(),
                                                                theme::TEXT_CAPTION,
                                                                theme::text_secondary(),
                                                            )
                                                            .font_family(theme::FONT_META)
                                                            .render(app, cx),
                                                        ),
                                                    )
                                                    .when(!app.stream_source_label.is_empty(), |el| {
                                                        el.child(Badge::source(
                                                            app.stream_source_label.clone(),
                                                            false,
                                                        ))
                                                    }),
                                            ),
                                    ),
                            )
                            .child(
                                IconButton::new(
                                    "player-like-btn",
                                    if is_liked {
                                        icons::HEART_FILL
                                    } else {
                                        icons::HEART_LINE
                                    },
                                )
                                .size(34.0)
                                .icon_size(17.0)
                                .variant(if is_liked {
                                    IconButtonVariant::Tinted
                                } else {
                                    IconButtonVariant::Subtle
                                })
                                .active_border(true)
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
                                        this.toggle_like(track_id.clone(), cx);
                                    }),
                                ),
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
                        .gap(px(if compact { 4.0 } else { 12.0 }))
                        .child(
                            IconButton::new("btn-shuffle", icons::SHUFFLE)
                                .size(34.0)
                                .icon_size(17.0)
                                .variant(if app.is_shuffled {
                                    IconButtonVariant::Tinted
                                } else {
                                    IconButtonVariant::Subtle
                                })
                                .active_border(true)
                                .indicator_dot(app.is_shuffled)
                                .render(
                                    app,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.toggle_shuffle(cx);
                                    }),
                                ),
                        )
                        .child(
                            IconButton::new("btn-prev", icons::PREV)
                                .size(34.0)
                                .icon_size(17.0)
                                .variant(IconButtonVariant::Subtle)
                                .active_border(true)
                                .render(
                                    app,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.prev_track(cx);
                                    }),
                                ),
                        )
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
                                icons::icon(icons::PAUSE, 18.0, theme::base_bg()).into_any_element()
                            } else {
                                icons::icon(icons::PLAY, 18.0, theme::base_bg()).into_any_element()
                            };
                            let wrapped: AnyElement = if reduced {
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
                            };
                            IconButton::new("btn-play-pause", icons::PLAY)
                                .size(40.0)
                                .variant(IconButtonVariant::SolidPrimary)
                                .render_with_icon(
                                    app,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.toggle_play_pause(cx);
                                    }),
                                    wrapped,
                                )
                        })
                        .child(
                            IconButton::new("btn-next", icons::NEXT)
                                .size(34.0)
                                .icon_size(17.0)
                                .variant(IconButtonVariant::Subtle)
                                .active_border(true)
                                .render(
                                    app,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.next_track(cx);
                                    }),
                                ),
                        )
                        .child(
                            IconButton::new(
                                "btn-repeat",
                                match app.repeat_mode {
                                    RepeatMode::One => icons::REPEAT_ONE,
                                    _ => icons::REPEAT,
                                },
                            )
                            .size(34.0)
                            .icon_size(17.0)
                            .variant(if app.repeat_mode != RepeatMode::Off {
                                IconButtonVariant::Tinted
                            } else {
                                IconButtonVariant::Subtle
                            })
                            .active_border(true)
                            .indicator_dot(app.repeat_mode != RepeatMode::Off)
                            .render(
                                app,
                                cx,
                                cx.listener(|this, _, _, cx| {
                                    this.cycle_repeat(cx);
                                }),
                            ),
                        ),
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
                                .text_size(px(theme::TEXT_CAPTION))
                                .font_family(theme::FONT_META)
                                .text_color(if app.dragging_seek {
                                    theme::text_primary()
                                } else {
                                    theme::text_muted()
                                })
                                .child(theme::format_duration(display_pos_ms)),
                        )
                        .child(
                            GlassSlider::new("seek-bar", progress, seek_bounds_cell)
                                .dragging(app.dragging_seek)
                                .thumb_size(12.0)
                                .time_tooltip(
                                    app.duration_ms,
                                    if app.dragging_seek {
                                        Some(progress)
                                    } else {
                                        app.seek_hover_ratio
                                    },
                                )
                                .render(
                                    app,
                                    accent,
                                    cx,
                                    cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                                        if this.current_track().is_none() || this.duration_ms == 0 {
                                            return;
                                        }
                                        this.dragging_seek = true;
                                        this.update_seek_preview_from_x(ev.position.x, cx);
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .w(px(38.0))
                                .text_size(px(theme::TEXT_CAPTION))
                                .font_family(theme::FONT_META)
                                .text_color(theme::text_muted())
                                .child(theme::format_duration(app.duration_ms)),
                        ),
                ),
        )
        // Player modes stay with playback controls, outside the Windows caption.
        .child(
            div()
                .w(px(controls_width))
                .flex_none()
                .flex()
                .items_center()
                .justify_end()
                .gap_1()
                .child(
                    IconButton::new("btn-lyrics", icons::LYRICS)
                        .size(34.0)
                        .icon_size(17.0)
                        .variant(if app.now_playing_open {
                            IconButtonVariant::Tinted
                        } else {
                            IconButtonVariant::Subtle
                        })
                        .active_border(true)
                        .indicator_dot(app.now_playing_open)
                        .render(
                            app,
                            cx,
                            cx.listener(|this, _, _, cx| {
                                this.toggle_now_playing(cx);
                            }),
                        ),
                )
                .child(
                    IconButton::new("btn-queue-bar", icons::QUEUE)
                        .size(34.0)
                        .icon_size(17.0)
                        .variant(if app.queue_open {
                            IconButtonVariant::Tinted
                        } else {
                            IconButtonVariant::Subtle
                        })
                        .active_border(true)
                        .indicator_dot(app.queue_open)
                        .render(
                            app,
                            cx,
                            cx.listener(|this, _, _, cx| {
                                this.toggle_queue(cx);
                            }),
                        ),
                )
                .child(
                    IconButton::new("btn-mini-player", icons::MINI_PLAYER)
                        .size(34.0)
                        .icon_size(17.0)
                        .variant(if app.mini_player_mode {
                            IconButtonVariant::Tinted
                        } else {
                            IconButtonVariant::Subtle
                        })
                        .active_border(true)
                        .render(
                            app,
                            cx,
                            cx.listener(|this, _, window, cx| {
                                this.toggle_mini_player(window, cx);
                            }),
                        ),
                )
                .child(
                    IconButton::new("btn-fullscreen", if fullscreen {
                        icons::FULLSCREEN_EXIT
                    } else {
                        icons::FULLSCREEN
                    })
                    .size(34.0)
                    .icon_size(17.0)
                    .variant(if fullscreen {
                        IconButtonVariant::Tinted
                    } else {
                        IconButtonVariant::Subtle
                    })
                    .active_border(true)
                    .render(app, cx, cx.listener(|this, _, window, cx| {
                        this.toggle_fullscreen(window, cx);
                    })),
                )
                .child(
                    div()
                        .id("volume-cluster")
                        .flex()
                        .items_center()
                        .gap_2()
                        .on_scroll_wheel(cx.listener(|this, ev: &gpui::ScrollWheelEvent, _, cx| {
                            cx.stop_propagation();
                            this.adjust_volume_wheel(ev, cx);
                        }))
                        .child(
                            IconButton::new(
                                "btn-mute",
                                if app.volume <= 0.001 {
                                    icons::VOLUME_MUTE
                                } else {
                                    icons::VOLUME
                                },
                            )
                            .size(34.0)
                            .icon_size(17.0)
                            .variant(IconButtonVariant::Subtle)
                            .active_border(true)
                            .render(
                                app,
                                cx,
                                cx.listener(|this, _, _, cx| {
                                    this.toggle_mute(cx);
                                }),
                            ),
                        )
                        .child(
                            GlassSlider::new("volume-bar", app.volume, vol_bounds_cell)
                                .dragging(app.dragging_vol)
                                .width(volume_width)
                                .thumb_size(11.0)
                                .on_scroll_wheel(cx.listener(
                                    |this, ev: &gpui::ScrollWheelEvent, _, cx| {
                                        this.adjust_volume_wheel(ev, cx);
                                    },
                                ))
                                .render(
                                    app,
                                    accent,
                                    cx,
                                    cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                                        this.dragging_vol = true;
                                        this.update_vol_from_x(ev.position.x, cx);
                                    }),
                                ),
                        )
                        .when(show_percentage, |el| el.child(
                            div()
                                .w(px(32.0))
                                .text_right()
                                .text_size(px(theme::TEXT_CAPTION))
                                .font_family(theme::FONT_META)
                                .text_color(if app.dragging_vol {
                                    theme::text_primary()
                                } else {
                                    theme::text_muted()
                                })
                                .child(format!("{volume_pct}%")),
                        )),
                ),
        ),
        )
}
