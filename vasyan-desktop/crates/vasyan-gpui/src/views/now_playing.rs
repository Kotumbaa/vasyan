use crate::app::VasyanApp;
use crate::icons;
use crate::motion;
use crate::theme::{self, FONT_FAMILY};
use crate::views::badge::Badge;
use crate::views::components;
use crate::views::icon_button::{IconButton, IconButtonVariant};
use crate::views::marquee::MarqueeText;
use crate::views::scroll_area::smooth_scroll_container;
use gpui::{
    Animation, AnimationExt as _, AnyElement, BoxShadow, Context, SharedString, Window, div,
    point, prelude::*, px,
};

fn lyric_clock(app: &VasyanApp) -> i128 {
    vasyan_core::models::LyricLine::clock(app.position_ms, app.lyrics_offset_ms())
}

pub fn active_lyric_index(app: &VasyanApp) -> Option<usize> {
    let clock = lyric_clock(app);
    app.lyrics_lines.iter().rposition(|line| {
        line.time_ms.is_some_and(|ms| i128::from(ms) <= clock)
    })
}

fn offset_controls(app: &VasyanApp, cx: &Context<VasyanApp>) -> AnyElement {
    let offset = app.lyrics_offset_ms();
    let value = if offset == 0 { "0 мс".to_string() } else { format!("{offset:+} мс") };
    div()
        .flex()
        .items_center()
        .gap_2()
        .text_sm()
        .text_color(theme::text_secondary())
        .child("Сдвиг текста")
        .children([("lyrics-later", "−250", -250), ("lyrics-reset", value.as_str(), 0),
                   ("lyrics-earlier", "+250", 250)].into_iter().map(|(id, label, delta)| {
            let key = motion::hover_key(id);
            let hover = app.hover_val(key);
            div()
                .id(id)
                .cursor_pointer()
                .rounded_xl()
                .px_3()
                .py_1()
                .bg(theme::hex_alpha(0xFFFFFF, 0.06 + 0.10 * hover))
                .on_hover(cx.listener(move |this, hovered, window, cx| {
                    this.set_hover(key, *hovered, window, cx);
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.adjust_lyrics_offset(delta, cx);
                }))
                .child(label.to_owned())
        }))
        .into_any_element()
}

pub fn render(
    app: &VasyanApp,
    viewport_w: f32,
    window: &Window,
    cx: &Context<VasyanApp>,
) -> AnyElement {
    let accent = theme::rgb_f32(app.accent_rgb, 1.0);
    let is_fs = window.is_fullscreen();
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
    let synced = app.lyrics_lines.iter().any(|line| line.time_ms.is_some());
    let offset = app.lyrics_offset_ms();
    let clock = lyric_clock(app);
    let prev_active_idx = app.prev_active_lyric;
    let track_gen = app.track_anim_gen;
    let lyric_gen = app.lyric_anim_gen;
    let reduced = app.reduced_motion;

    // Responsive cover & column sizing for 1080p vs 2K/4K fullscreen
    let is_wide = viewport_w >= 1500.0 || is_fs;
    let cover_size = if is_fs {
        380.0
    } else if is_wide {
        360.0
    } else {
        270.0
    };
    let left_col_w = if is_fs {
        400.0
    } else if is_wide {
        390.0
    } else {
        290.0
    };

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
        .pt_3()
        .pb(px(96.0))
        .flex()
        .flex_col()
        .gap_5()
        .font_family(FONT_FAMILY)
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    components::BackHeader::new("np-back-btn", "Сейчас играет")
                        .prominent(true)
                        .render(
                            app,
                            cx,
                            cx.listener(|this, _, _, cx| {
                                this.close_now_playing(cx);
                            }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            IconButton::new("np-mini-btn", icons::MINI_PLAYER)
                                .size(34.0)
                                .icon_size(17.0)
                                .variant(IconButtonVariant::Subtle)
                                .render(
                                    app,
                                    cx,
                                    cx.listener(|this, _, window, cx| {
                                        this.toggle_mini_player(window, cx);
                                    }),
                                ),
                        )
                        .child(
                            IconButton::new(
                                "np-fullscreen-btn",
                                if is_fs {
                                    icons::FULLSCREEN_EXIT
                                } else {
                                    icons::FULLSCREEN
                                },
                            )
                            .size(34.0)
                            .icon_size(17.0)
                            .variant(if is_fs {
                                IconButtonVariant::Tinted
                            } else {
                                IconButtonVariant::Subtle
                            })
                            .active_border(is_fs)
                            .render(
                                app,
                                cx,
                                cx.listener(|this, _, window, cx| {
                                    this.toggle_fullscreen(window, cx);
                                }),
                            ),
                        ),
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
                                        .w_full()
                                        .min_w_0()
                                        .cursor_pointer()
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
                                        .child(
                                            MarqueeText::new(
                                                "np-title",
                                                track.title.clone(),
                                                theme::TEXT_HERO,
                                                if title_h > 0.3 {
                                                    accent
                                                } else {
                                                    theme::text_primary()
                                                },
                                            )
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .render(app, cx),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("np-track-artist")
                                        .w_full()
                                        .min_w_0()
                                        .cursor_pointer()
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
                                        .child(
                                            MarqueeText::new(
                                                "np-artist",
                                                track.artist_names(),
                                                theme::TEXT_SUBTITLE,
                                                if artist_h > 0.3 {
                                                    theme::text_primary()
                                                } else {
                                                    theme::text_secondary()
                                                },
                                            )
                                            .font_family(theme::FONT_META)
                                            .line_height(theme::LEADING_NORMAL)
                                            .render(app, cx),
                                        ),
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
                                    el.child(Badge::source(app.stream_source_label.clone(), true))
                                })
                                .child(
                                    IconButton::new(
                                        "np-like-btn",
                                        if is_liked {
                                            icons::HEART_FILL
                                        } else {
                                            icons::HEART_LINE
                                        },
                                    )
                                    .size(36.0)
                                    .icon_size(17.0)
                                    .variant(IconButtonVariant::Subtle)
                                    .icon_color(if is_liked {
                                        accent
                                    } else {
                                        theme::text_secondary()
                                    })
                                    .render(
                                        app,
                                        cx,
                                        cx.listener(move |this, _, _, cx| {
                                            this.toggle_like(track_id.clone(), cx);
                                        }),
                                    ),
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
                        .when(synced, |el| el.child(offset_controls(app, cx)))
                        .child(
                            smooth_scroll_container(
                                "lyrics-scroll",
                                &app.lyrics_scroll,
                                |this| &mut this.lyrics_scroll,
                                cx,
                            )
                            .flex_1()
                            .min_h_0()
                            .min_w_0()
                            .w_full()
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
                                    let neighbor = active_idx.is_some_and(|a| idx.abs_diff(a) == 1);
                                    let is_prev_active =
                                        !is_active && prev_active_idx == Some(idx);
                                    let target_ms = line.seek_ms(offset);
                                    let lhk = motion::hover_key_indexed("lyric-line", idx);
                                    let lh = app.hover_val(lhk);

                                    let color = if is_active || !synced {
                                        theme::text_primary()
                                    } else if neighbor || active_idx.is_none() {
                                        theme::text_secondary().opacity(0.78 + 0.22 * lh)
                                    } else {
                                        theme::text_secondary().opacity(0.50 + 0.40 * lh)
                                    };
                                    let mut text = gpui::StyledText::new(line.text.clone());
                                    if is_active {
                                        if let Some(range) = line.active_word(clock) {
                                            text = text.with_highlights([(range, gpui::HighlightStyle {
                                                background_color: Some(accent.opacity(0.40)),
                                                ..Default::default()
                                            })]);
                                        }
                                    }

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
                                        .flex_shrink_0()
                                        .text_size(px(if is_active { 24.0 } else { 20.0 }))
                                        .font_weight(if is_active {
                                            gpui::FontWeight::BOLD
                                        } else {
                                            gpui::FontWeight::MEDIUM
                                        })
                                        .text_color(color)
                                        .child(text);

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
