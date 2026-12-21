//! Компактный режим мини-плеера (400x176, поверх всех окон).

use crate::app::VasyanApp;
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use crate::views::components;
use crate::views::icon_button::{IconButton, IconButtonVariant};
use crate::views::marquee::MarqueeText;
use crate::views::slider::GlassSlider;
use crate::win32_window;
use gpui::{
    Animation, AnimationExt as _, AnyElement, Context, MouseButton, ObjectFit,
    WindowControlArea, div, img, linear_color_stop, linear_gradient, prelude::*,
    pulsating_between, px,
};

pub fn render(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let current = app.current_track().cloned();
    let duration = app.duration_ms.max(1);
    let display_pos_ms = app.seek_preview_ms.unwrap_or(app.position_ms);
    let progress = (display_pos_ms as f32 / duration as f32).clamp(0.0, 1.0);
    let reduced = app.reduced_motion;
    let ambient_p = app.play_ambient_spring.value.clamp(0.0, 1.0);
    let backdrop = theme::rgb_f32(
        theme::blend_rgb(theme::BASE_BG_RGB, app.backdrop_rgb, 0.65 * ambient_p),
        1.0,
    );
    let blurred_bg = app.current_blurred_cover();
    let seek_bounds_cell = app.seek_bar_bounds.clone();

    div()
        .id("mini-player-root")
        .size_full()
        .relative()
        .overflow_hidden()
        .font_family(FONT_FAMILY)
        .bg(linear_gradient(
            145.0,
            linear_color_stop(backdrop.opacity(theme::WINDOW_ALPHA), 0.0),
            linear_color_stop(theme::base_bg().opacity(theme::WINDOW_ALPHA), 0.85),
        ))
        .on_scroll_wheel(cx.listener(|this, ev: &gpui::ScrollWheelEvent, _, cx| {
            cx.stop_propagation();
            this.adjust_volume_wheel(ev, cx);
        }))
        .when_some(blurred_bg, |el, blur_img| {
            el.child(
                img(blur_img)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .opacity(0.08 + 0.14 * ambient_p),
            )
        })
        // Contrast scrim so text and icons always remain legible on bright/light covers
        .child(
            div()
                .absolute()
                .inset_0()
                .bg(theme::hex_alpha(theme::BASE_BG_HEX, 0.42)),
        )
        .child(
            div()
                .relative()
                .size_full()
                .px_3()
                .pt_2()
                .pb_2p5()
                .flex()
                .flex_col()
                .justify_between()
                .gap_1p5()
                // Compact draggable header bar
                .child(
                    div()
                        .w_full()
                        .h(px(26.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .id("mini-drag-handle")
                                .when(cfg!(target_os = "macos"), |el| el.pl(px(76.0)))
                                .flex_1()
                                .h_full()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .window_control_area(WindowControlArea::Drag)
                                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                    cx.stop_propagation();
                                    if cfg!(target_os = "macos") {
                                        window.start_window_move();
                                    } else {
                                        win32_window::start_drag();
                                    }
                                })
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme::text_muted())
                                        .child("vasyan"),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(
                                    IconButton::new("mini-expand-btn", icons::EXPAND)
                                        .size(28.0)
                                        .icon_size(14.0)
                                        .variant(IconButtonVariant::Tinted)
                                        .active_border(true)
                                        .icon_color(theme::text_primary())
                                        .render(
                                            app,
                                            cx,
                                            cx.listener(|this, _, window, cx| {
                                                this.toggle_mini_player(window, cx);
                                            }),
                                        ),
                                )
                                .when(!cfg!(target_os = "macos"), |el| el.child(
                                    IconButton::new("mini-close-btn", icons::WIN_CLOSE)
                                        .size(28.0)
                                        .icon_size(14.0)
                                        .variant(IconButtonVariant::Tinted)
                                        .active_border(true)
                                        .icon_color(theme::text_primary())
                                        .render(
                                            app,
                                            cx,
                                            |_, window, _| {
                                                window.remove_window();
                                            },
                                        ),
                                )),
                        ),
                )
                // Main row: cover + marquee title/artist + like + transport
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(match current.as_ref() {
                            Some(track) => {
                                let cover = app.cover_for_track(track);
                                let is_liked = app.liked_ids.contains(&track.id);
                                let track_id = track.id.clone();
                                let like_hk = motion::hover_key("mini-like-btn");
                                let like_h = app.hover_val(like_hk);
                                let just_liked = !reduced
                                    && is_liked
                                    && app.last_liked_track_id.as_deref()
                                        == Some(track.id.as_str());
                                let like_gen = app.like_anim_gen;

                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap_2p5()
                                    .child(if reduced {
                                        components::render_cover(cover, 52.0, 11.0)
                                    } else {
                                        div()
                                            .child(components::render_cover(cover, 52.0, 11.0))
                                            .with_animation(
                                                ("mini-cover-fade", app.track_anim_gen),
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
                                                    "mini-title",
                                                    track.title.clone(),
                                                    theme::TEXT_BODY,
                                                    theme::text_primary(),
                                                )
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .render(app, cx),
                                            )
                                            .child(
                                                MarqueeText::new(
                                                    "mini-artist",
                                                    track.artist_names(),
                                                    theme::TEXT_CAPTION,
                                                    theme::text_secondary(),
                                                )
                                                .font_family(theme::FONT_META)
                                                .render(app, cx),
                                            ),
                                    )
                                    .child(
                                        IconButton::new(
                                            "mini-like-btn",
                                            if is_liked {
                                                icons::HEART_FILL
                                            } else {
                                                icons::HEART_LINE
                                            },
                                        )
                                        .size(32.0)
                                        .icon_size(15.0)
                                        .variant(if is_liked {
                                            IconButtonVariant::Tinted
                                        } else {
                                            IconButtonVariant::Subtle
                                        })
                                        .active_border(is_liked)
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
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(theme::text_muted())
                                .child("Ничего не играет")
                                .into_any_element(),
                        })
                        .child(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    IconButton::new("mini-prev", icons::PREV)
                                        .size(34.0)
                                        .icon_size(16.0)
                                        .variant(IconButtonVariant::Tinted)
                                        .active_border(true)
                                        .icon_color(theme::text_primary())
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
                                            .w(px(9.0))
                                            .h(px(9.0))
                                            .rounded_full()
                                            .bg(theme::base_bg());
                                        if reduced {
                                            dot.opacity(0.65).into_any_element()
                                        } else {
                                            dot.with_animation(
                                                "mini-buffering-pulse",
                                                Animation::new(motion::DURATION_BUFFERING)
                                                    .repeat()
                                                    .with_easing(pulsating_between(0.3, 1.0)),
                                                |el, t| el.opacity(t),
                                            )
                                            .into_any_element()
                                        }
                                    } else if app.is_playing {
                                        icons::icon(icons::PAUSE, 17.0, theme::base_bg())
                                            .into_any_element()
                                    } else {
                                        icons::icon(icons::PLAY, 17.0, theme::base_bg())
                                            .into_any_element()
                                    };
                                    IconButton::new("mini-play-pause", icons::PLAY)
                                        .size(38.0)
                                        .variant(IconButtonVariant::SolidPrimary)
                                        .render_with_icon(
                                            app,
                                            cx,
                                            cx.listener(|this, _, _, cx| {
                                                this.toggle_play_pause(cx);
                                            }),
                                            icon_el,
                                        )
                                })
                                .child(
                                    IconButton::new("mini-next", icons::NEXT)
                                        .size(34.0)
                                        .icon_size(16.0)
                                        .variant(IconButtonVariant::Tinted)
                                        .active_border(true)
                                        .icon_color(theme::text_primary())
                                        .render(
                                            app,
                                            cx,
                                            cx.listener(|this, _, _, cx| {
                                                this.next_track(cx);
                                            }),
                                        ),
                                ),
                        ),
                )
                // Seek row with time tooltip under cursor
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(px(34.0))
                                .text_right()
                                .text_size(px(11.0))
                                .font_family(theme::FONT_META)
                                .text_color(if app.dragging_seek {
                                    theme::text_primary()
                                } else {
                                    theme::text_muted()
                                })
                                .child(theme::format_duration(display_pos_ms)),
                        )
                        .child(
                            GlassSlider::new("mini-seek-bar", progress, seek_bounds_cell)
                                .dragging(app.dragging_seek)
                                .thumb_size(11.0)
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
                                .w(px(34.0))
                                .text_size(px(11.0))
                                .font_family(theme::FONT_META)
                                .text_color(theme::text_muted())
                                .child(theme::format_duration(app.duration_ms)),
                        ),
                ),
        )
        .into_any_element()
}
