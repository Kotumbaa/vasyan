use crate::app::VasyanApp;
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use crate::views::components;
use gpui::{
    Animation, AnimationExt as _, AnyElement, BoxShadow, Context, SharedString, div, point,
    prelude::*, px,
};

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

pub fn render(app: &VasyanApp, viewport_w: f32, cx: &Context<VasyanApp>) -> AnyElement {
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

    // Responsive cover & column sizing for 1080p vs 2K/4K fullscreen
    let is_wide = viewport_w >= 1500.0;
    let cover_size = if is_wide { 360.0 } else { 270.0 };
    let left_col_w = if is_wide { 390.0 } else { 290.0 };

    let back_hk = motion::hover_key("np-back-btn");
    let back_h = app.hover_val(back_hk);
    let like_hk = motion::hover_key("np-like-btn");
    let like_h = app.hover_val(like_hk);
    let title_hk = motion::hover_key("np-title-btn");
    let title_h = app.hover_val(title_hk);
    let artist_hk = motion::hover_key("np-artist-btn");
    let artist_h = app.hover_val(artist_hk);
    let album_label = track
        .album
        .as_ref()
        .map(|a| a.title.trim().to_string())
        .filter(|s| !s.is_empty());
    let track_for_album = track.clone();
    let track_for_artist = track.clone();

    div()
        .size_full()
        .max_w(px(1200.0))
        .mx_auto()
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
                        .bg(theme::hex_alpha(0xFFFFFF, 0.08 + 0.09 * back_h))
                        .active(|s| s.opacity(0.78))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap_1()
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme::text_primary())
                        .on_hover(cx.listener(move |this, hovered, window, cx| {
                            this.set_hover(back_hk, *hovered, window, cx);
                        }))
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
                .min_w_0()
                .w_full()
                .flex()
                .gap_10()
                .items_center()
                .child(
                    div()
                        .w(px(left_col_w))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap_5()
                        .child({
                            let cover_box = div()
                                .w(px(cover_size))
                                .h(px(cover_size))
                                .rounded(px(24.0))
                                .shadow(vec![BoxShadow {
                                    color: theme::hex_alpha(0x000000, 0.45),
                                    offset: point(px(0.0), px(18.0)),
                                    blur_radius: px(42.0),
                                    spread_radius: px(0.0),
                                }])
                                .child(components::render_cover(cover, cover_size, 24.0));
                            if reduced {
                                cover_box.into_any_element()
                            } else {
                                cover_box
                                    .with_animation(
                                        ("np-cover-fade", track_gen),
                                        Animation::new(motion::DURATION_NORMAL)
                                            .with_easing(motion::ease_out_strong),
                                        |el, t| el.opacity(0.28 + 0.72 * t),
                                    )
                                    .into_any_element()
                            }
                        })
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .id("np-track-title")
                                        .cursor_pointer()
                                        .text_2xl()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(if title_h > 0.3 {
                                            accent
                                        } else {
                                            theme::text_primary()
                                        })
                                        .on_hover(cx.listener(
                                            move |this, hovered, window, cx| {
                                                this.set_hover(title_hk, *hovered, window, cx);
                                            },
                                        ))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_album_for_track(
                                                track_for_album.clone(),
                                                cx,
                                            );
                                        }))
                                        .child(track.title.clone()),
                                )
                                .child(
                                    div()
                                        .id("np-track-artist")
                                        .cursor_pointer()
                                        .text_base()
                                        .text_color(if artist_h > 0.3 {
                                            theme::text_primary()
                                        } else {
                                            theme::text_secondary()
                                        })
                                        .on_hover(cx.listener(
                                            move |this, hovered, window, cx| {
                                                this.set_hover(artist_hk, *hovered, window, cx);
                                            },
                                        ))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_artist_for_track(
                                                track_for_artist.clone(),
                                                cx,
                                            );
                                        }))
                                        .child(track.artist_names()),
                                )
                                .when_some(album_label, |col, alb| {
                                    let tr = track.clone();
                                    col.child(
                                        div()
                                            .id("np-album-pill")
                                            .mt(px(2.0))
                                            .cursor_pointer()
                                            .text_xs()
                                            .text_color(theme::text_muted())
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.open_album_for_track(tr.clone(), cx);
                                            }))
                                            .child(format!("Альбом: {alb}")),
                                    )
                                }),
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
                                            .bg(theme::hex_alpha(0xFFFFFF, 0.10))
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme::text_secondary())
                                            .child(app.stream_source_label.clone()),
                                    )
                                })
                                .child(
                                    div()
                                        .id("np-like-btn")
                                        .w(px(36.0))
                                        .h(px(36.0))
                                        .rounded_full()
                                        .bg(theme::hex_alpha(0xFFFFFF, 0.08 + 0.10 * like_h))
                                        .active(|s| s.opacity(0.72))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .on_hover(cx.listener(move |this, hovered, window, cx| {
                                            this.set_hover(like_hk, *hovered, window, cx);
                                        }))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.toggle_like(track_id.clone(), cx);
                                        }))
                                        .child(icons::icon(
                                            if is_liked {
                                                icons::HEART_FILL
                                            } else {
                                                icons::HEART_LINE
                                            },
                                            17.0,
                                            if is_liked {
                                                accent
                                            } else {
                                                theme::text_secondary()
                                            },
                                        )),
                                ),
                        ),
                )
                // Clean frameless lyrics column directly on the ambient backdrop (Apple Music / Electron style)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .max_w(px(680.0))
                        .h_full()
                        .min_h_0()
                        .py_2()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(
                            div()
                                .id("lyrics-scroll")
                                .track_scroll(&app.lyrics_scroll.handle)
                                .on_scroll_wheel(cx.listener(|this, ev, _, cx| {
                                    cx.stop_propagation();
                                    this.lyrics_scroll.on_wheel(ev, this.reduced_motion);
                                    cx.notify();
                                }))
                                .flex_1()
                                .min_h_0()
                                .min_w_0()
                                .w_full()
                                .overflow_y_scroll()
                                .pr_3()
                                .flex()
                                .flex_col()
                                .gap_2p5()
                                .when(app.lyrics_loading, |el| {
                                    el.child(
                                        div()
                                            .py_8()
                                            .text_base()
                                            .text_color(theme::text_muted())
                                            .child("Поиск текста песни..."),
                                    )
                                })
                                .when_some(app.lyrics_error.as_ref(), |el, err| {
                                    let friendly = if err.contains("404")
                                        || err.contains("LYRICS_NOT_FOUND")
                                        || err.to_lowercase().contains("not found")
                                    {
                                        "Текст песни не найден"
                                    } else {
                                        "Не удалось загрузить текст песни"
                                    };
                                    el.child(
                                        div()
                                            .py_8()
                                            .text_base()
                                            .text_color(theme::text_muted())
                                            .child(friendly),
                                    )
                                })
                                .when(
                                    !app.lyrics_loading
                                        && app.lyrics_error.is_none()
                                        && app.lyrics_lines.is_empty(),
                                    |el| {
                                        el.child(
                                            div()
                                                .py_8()
                                                .text_base()
                                                .text_color(theme::text_muted())
                                                .child("Текст песни не найден"),
                                        )
                                    },
                                )
                                .children(app.lyrics_lines.iter().enumerate().map(|(idx, line)| {
                                    let is_active = active_idx == Some(idx);
                                    let is_past = active_idx.map(|a| idx < a).unwrap_or(false);
                                    let is_prev_active =
                                        !is_active && prev_active_idx == Some(idx);
                                    let target_ms = line.time_ms;
                                    let lhk = motion::hover_key_indexed("lyric-line", idx);
                                    let lh = app.hover_val(lhk);

                                    let color = if is_active {
                                        theme::text_primary()
                                    } else if is_past {
                                        theme::text_secondary().opacity(0.45 + 0.35 * lh)
                                    } else {
                                        theme::text_secondary().opacity(0.70 + 0.28 * lh)
                                    };

                                    let row = div()
                                        .id(SharedString::from(format!("lyric-{idx}")))
                                        .w_full()
                                        .px_3p5()
                                        .py_2()
                                        .rounded_xl()
                                        .when(target_ms.is_some(), |el| {
                                            let ms = target_ms.unwrap_or(0);
                                            el.cursor_pointer()
                                                .bg(theme::hex_alpha(0xFFFFFF, 0.08 * lh))
                                                .active(|s| s.opacity(0.75))
                                                .on_hover(cx.listener(
                                                    move |this, hovered, window, cx| {
                                                        this.set_hover(lhk, *hovered, window, cx);
                                                    },
                                                ))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.seek_to(ms, cx);
                                                }))
                                        })
                                        .text_xl()
                                        .font_weight(if is_active {
                                            gpui::FontWeight::BOLD
                                        } else {
                                            gpui::FontWeight::MEDIUM
                                        })
                                        .text_color(color)
                                        .child(line.text.clone());

                                    if is_active {
                                        if reduced {
                                            row.bg(accent.opacity(0.18)).into_any_element()
                                        } else {
                                            row.with_animation(
                                                ("lyric-active", lyric_gen),
                                                Animation::new(motion::DURATION_LYRICS)
                                                    .with_easing(motion::ease_out_strong),
                                                move |el, t| {
                                                    el.bg(accent.opacity(0.18 * t))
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
                                            move |el, t| el.bg(accent.opacity(0.18 * (1.0 - t))),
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
